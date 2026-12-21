use std::sync::{Arc, OnceLock};

use crate::model::e5_base::Embedder;
use crate::structs::stage_structs::{CoverData, StageLyricsRequest};
use folia_stage::*;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nowhear::types::PlaybackState::*;
use nowhear::{MediaEvent, MediaSource, MediaSourceBuilder};
use reqwest::Client;
use reqwest::StatusCode;
use reqwest::header::HeaderMap;

use futures::StreamExt;
use tokio::signal;
use tracing::{Level, error, info};

static FOLIA_URL: OnceLock<String> = OnceLock::new();
static FOLIA_TOKEN: OnceLock<String> = OnceLock::new();

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt().with_max_level(Level::INFO).init();
    info!("尝试读取 connection.json");
    let (url, token) = match get_stage_api() {
        Ok((url, token)) => (url, token),
        Err(e) => {
            error!("{e}");
            std::process::exit(1);
        }
    };
    FOLIA_URL.set(url)?;
    FOLIA_TOKEN.set(format!("Bearer {}", token))?;
    info!("初始化 multilingual-e5-base 模型 仅在 .cache 文件夹内容失踪时下载");
    let model = Embedder::new()?;

    let mut folia_header = HeaderMap::new();
    folia_header.insert("Authorization", FOLIA_TOKEN.get().unwrap().parse().unwrap());
    let folia_client = Client::builder().default_headers(folia_header).build()?;

    tokio::select! {
        _ = start_service(&folia_client, &model) => {},
        _ = signal::ctrl_c() => {
            println!("\n收到 Ctrl+C，开始清理资源...");
        },
    }

    // 释放 Folia Stage 状态
    let url = format!("{}{}", FOLIA_URL.get().unwrap(), "/stage/state");
    folia_client.delete(url).send().await?;

    Ok(())
}

async fn start_service(
    client: &Client,
    model: &Embedder,
) -> Result<(), Box<dyn std::error::Error>> {
    let ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36";
    let mut header = HeaderMap::new();
    header.insert(reqwest::header::USER_AGENT, ua.parse().unwrap());
    let lyric_service_client = Client::builder().default_headers(header).build().unwrap();

    let source = MediaSourceBuilder::new().build().await?;
    let mut stream = source.event_stream().await?;

    while let Some(event) = stream.next().await {
        match event {
            MediaEvent::TrackChanged { player_name, track } => {
                info!(
                    "当前播放 | 歌名: {} 歌手: {}",
                    track.title.clone(),
                    track.artist.clone().join(", ")
                );

                let lyric_source = auto_select_lyric(
                    &lyric_service_client,
                    track.title.clone(),
                    track.duration.map(|d| d.as_secs() as u64).unwrap_or(0),
                    track.artist.clone().join(", "),
                    track.album.clone().unwrap_or("".into()),
                    &model,
                )
                .await
                .inspect_err(|e| error!("{e}"))
                .ok();

                let cover = track.artwork.and_then(|artwork| {
                    artwork.as_bytes().map(|bytes| {
                        Arc::new(CoverData {
                            mime_type: "image/png".to_string(),
                            data: STANDARD.encode(bytes),
                        })
                    })
                });

                let url = format!("{}{}", FOLIA_URL.get().unwrap(), "/stage/lyrics");

                let req = StageLyricsRequest {
                    title: Some(track.title),
                    artist: Some(track.artist.join(", ")),
                    album: track.album,
                    duration_ms: track.duration.map(|d| d.as_millis() as u128),
                    cover,
                    lyric_source: lyric_source,
                    position_ms: Some(0),
                    paused: Some(false),
                };

                let resp = client.post(url).json(&req).send().await.unwrap();
                match resp.status() {
                    StatusCode::OK => {}
                    _ => {
                        error!("MediaSession 发送异常: {}", resp.text().await.unwrap());
                    }
                }
            }

            MediaEvent::StateChanged { player_name, state } => match state {
                Playing => {
                    let clock_url =
                        format!("{}{}", FOLIA_URL.get().unwrap(), "/stage/lyrics/clock");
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
                    let clock_url =
                        format!("{}{}", FOLIA_URL.get().unwrap(), "/stage/lyrics/clock");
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
                    let url = format!("{}{}", FOLIA_URL.get().unwrap(), "/stage/state");
                    client.delete(url).send().await?;
                }
            },

            MediaEvent::PositionChanged {
                player_name,
                position,
            } => {
                let url = format!("{}{}", FOLIA_URL.get().unwrap(), "/stage/lyrics/clock");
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
