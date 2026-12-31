use std::collections::HashMap;
use std::fs::{File, exists};
use std::io::{self, BufReader, IsTerminal};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::OnceLock;

use crate::model::e5_base::E5BaseInt8;
use crate::structs::stage_structs::{CoverData, StageLyricsRequest};
use clap::Parser;
use folia_stage::*;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nowhear::Track;
use nowhear::types::PlaybackState::*;
use nowhear::{Artwork, MediaEvent, MediaSource, MediaSourceBuilder};
use reqwest::Client;
use reqwest::StatusCode;
use reqwest::header::HeaderMap;

use futures::StreamExt;
use tokio::signal;
use tracing::{Level, error, info, warn};

static FOLIA_URL: OnceLock<String> = OnceLock::new();
static FOLIA_TOKEN: OnceLock<String> = OnceLock::new();
static E5_MODEL_PATH: OnceLock<PathBuf> = OnceLock::new();

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt().with_max_level(Level::INFO).init();

    match Args::parse() {
        Args {
            config: Some(Commands::Config),
            ..
        } => {
            match config_screen() {
                Ok(()) => {}
                Err(e) => {
                    error!(e);
                    std::process::exit(-1);
                }
            };
        }
        Args {
            e5_model_path: Some(e5_path),
            ..
        } => {
            E5_MODEL_PATH.get_or_init(|| e5_path);
        }
        _ => {}
    };

    if exists("setting.json").unwrap() {
        let file = File::open("setting.json").unwrap();
        let reader = BufReader::new(file);
        let config: ConfigFile = serde_json::from_reader(reader).unwrap();
        E5_MODEL_PATH.get_or_init(|| config.e5_model_path.into());
    } else {
        warn!("你还没有进行过设定 运行 folia-stage config 进行设定");
    }

    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            error!("{e}");

            if io::stdin().is_terminal() {
                eprintln!("\n按 Enter 键退出...");
                let _ = io::stdin().read_line(&mut String::new());
            }

            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    info!("尝试读取 connection.json");
    let (url, token) = get_stage_api()?;

    FOLIA_URL.set(url).map_err(|_| "URL 重复初始化")?;
    FOLIA_TOKEN
        .set(format!("Bearer {}", token))
        .map_err(|_| "Token 重复初始化")?;

    info!("初始化 multilingual-e5-base 模型 若没有该模型请自行下载");
    let model = match E5_MODEL_PATH.get() {
        Some(path) => {
            info!("使用自定义模型路径: {}", path.display());
            E5BaseInt8::with_path(path)?
        }
        None => {
            info!("使用默认模型路径");
            E5BaseInt8::new()?
        }
    };

    let mut folia_header = HeaderMap::new();
    folia_header.insert("Authorization", FOLIA_TOKEN.get().unwrap().parse().unwrap());

    let folia_client = Client::builder().default_headers(folia_header).build()?;

    let result = tokio::select! {
        result = start_service(&folia_client, &model) => result,
        _ = signal::ctrl_c() => {
            println!("\n收到 Ctrl+C，开始清理资源...");
            Ok(())
        },
    };

    // 释放 Folia Stage 状态
    let url = format!("{}/stage/state", FOLIA_URL.get().unwrap());
    let _ = folia_client
        .delete(url)
        .timeout(std::time::Duration::from_secs(2))
        .send()
        .await;

    result
}

async fn start_service(
    client: &Client,
    model: &E5BaseInt8,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36";
    let mut header = HeaderMap::new();
    header.insert(reqwest::header::USER_AGENT, ua.parse().unwrap());
    let lyric_service_client = Client::builder().default_headers(header).build().unwrap();

    let source = MediaSourceBuilder::new().build().await?;
    let mut stream = source.event_stream().await?;

    let mut player_lock = PlayerLock::default();

    while let Some(event) = stream.next().await {
        let Some(event) = player_lock.handle(event) else {
            continue;
        };

        match event {
            MediaEvent::TrackChanged { player_name, track } => {
                info!(
                    "当前播放 | 播放器: {} 歌名: {} 歌手: {}",
                    player_name,
                    track.title,
                    track.artist.join(", ")
                );

                let lyric_source = auto_select_lyric(
                    &lyric_service_client,
                    &track.title,
                    track.duration.map(|d| d.as_millis()).unwrap_or(0),
                    &track.artist.join(", "),
                    &track.album.clone().unwrap_or("".into()),
                    &model,
                )
                .await
                .inspect_err(|e| error!("{e}"))
                .ok();

                let (cover_url, cover) = match track.artwork {
                    Some(Artwork::Url { url }) => (Some(url), None),

                    Some(Artwork::Bytes { mime, data }) => {
                        let cover = CoverData {
                            mime_type: mime.unwrap_or_else(|| "image/jpeg".into()),
                            data: STANDARD.encode(data.as_ref()),
                        };

                        (None, Some(cover))
                    }

                    None => (None, None),
                };

                let url = format!("{}/stage/lyrics", FOLIA_URL.get().unwrap());

                let req = StageLyricsRequest {
                    title: Some(track.title),
                    artist: Some(track.artist.join(", ")),
                    album: track.album,
                    duration_ms: track.duration.map(|d| d.as_millis()),
                    cover_url: cover_url,
                    cover: cover,
                    lyric_source: lyric_source,
                    position_ms: Some(0),
                    paused: Some(false),
                };

                let resp = client.post(url).json(&req).send().await?;
                match resp.status() {
                    StatusCode::OK => {}
                    _ => {
                        error!("MediaSession 发送异常: {}", resp.text().await.unwrap());
                    }
                }
            }

            MediaEvent::StateChanged {
                player_name: _,
                state,
            } => match state {
                Playing => {
                    let clock_url = format!("{}/stage/lyrics/clock", FOLIA_URL.get().unwrap());
                    update_status(false);
                    let clock_req = get_stage_lyrics_clock();
                    let resp = client.post(clock_url).json(&*clock_req).send().await?;
                    match resp.status() {
                        StatusCode::OK => {}
                        _ => {
                            error!("MediaSession 发送异常: {}", resp.text().await?);
                        }
                    }
                }
                Paused => {
                    let clock_url = format!("{}/stage/lyrics/clock", FOLIA_URL.get().unwrap());
                    update_status(true);
                    let clock_req = get_stage_lyrics_clock();
                    let resp = client.post(clock_url).json(&*clock_req).send().await?;
                    match resp.status() {
                        StatusCode::OK => {}
                        _ => {
                            error!("MediaSession 发送异常: {}", resp.text().await?);
                        }
                    }
                }
                Stopped => {
                    let url = format!("{}/stage/state", FOLIA_URL.get().unwrap());
                    let _ = client
                        .delete(url)
                        .timeout(std::time::Duration::from_secs(2))
                        .send()
                        .await;
                }
            },

            MediaEvent::PositionChanged {
                player_name: _,
                position,
            } => {
                let url = format!("{}/stage/lyrics/clock", FOLIA_URL.get().unwrap());
                let ps = position.as_millis();
                update_position(ps, false);

                let clock_req = get_stage_lyrics_clock();
                let resp = client.post(url).json(&*clock_req).send().await?;
                match resp.status() {
                    StatusCode::OK => {}
                    _ => {
                        error!("MediaSession 发送异常: {}", resp.text().await?);
                    }
                }
            }

            _ => {}
        }
    }

    Ok(())
}

/// 不应该被搜寻的播放器
fn should_ignore_player(player_name: &str) -> bool {
    player_name.eq_ignore_ascii_case("top.izuna.foliamajor")
}

#[derive(Default)]
struct PlayerLock {
    active: Option<String>,
    tracks: HashMap<String, Track>,
}

impl PlayerLock {
    fn handle(&mut self, event: MediaEvent) -> Option<MediaEvent> {
        let player_name = match &event {
            MediaEvent::TrackChanged { player_name, .. }
            | MediaEvent::StateChanged { player_name, .. }
            | MediaEvent::PositionChanged { player_name, .. }
            | MediaEvent::PlayerRemoved { player_name } => player_name,
            _ => return None,
        };

        if should_ignore_player(player_name) {
            return None;
        }

        let is_active = self.active.as_deref() == Some(player_name.as_str());

        match event {
            MediaEvent::TrackChanged { player_name, track } => {
                // nowhear 可能先发送 TrackChanged，再发送 Playing
                self.tracks.insert(player_name.clone(), track.clone());

                if !is_active {
                    return None;
                }

                Some(MediaEvent::TrackChanged { player_name, track })
            }

            MediaEvent::StateChanged {
                player_name,
                state: Playing,
            } => {
                if self.active.is_none() {
                    info!("锁定播放器: {}", player_name);

                    self.active = Some(player_name.clone());

                    if let Some(track) = self.tracks.get(&player_name).cloned() {
                        return Some(MediaEvent::TrackChanged { player_name, track });
                    }
                } else if !is_active {
                    return None;
                }

                Some(MediaEvent::StateChanged {
                    player_name,
                    state: Playing,
                })
            }

            MediaEvent::StateChanged {
                player_name,
                state: Stopped,
            } => {
                if !is_active {
                    return None;
                }

                info!("释放播放器: {}", player_name);

                self.active = None;

                Some(MediaEvent::StateChanged {
                    player_name,
                    state: Stopped,
                })
            }

            MediaEvent::PlayerRemoved { player_name } => {
                self.tracks.remove(&player_name);

                if !is_active {
                    return None;
                }

                info!("播放器已退出，释放锁定: {}", player_name);

                self.active = None;

                Some(MediaEvent::StateChanged {
                    player_name,
                    state: Stopped,
                })
            }

            event if is_active => Some(event),

            _ => None,
        }
    }
}
