use std::sync::{Arc, LazyLock, OnceLock};

mod lrclib;
mod model;
mod structs;
use crate::lrclib::lrclib_service::fetch_lyric;
use crate::lrclib::lrclib_structs::StageNavidromeLyricSource;
use crate::model::e5_base::Embedder;
use crate::structs::stage_structs::StageLyricsClockRequest;
use folia_stage::*;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nowhear::types::PlaybackState::*;
use nowhear::{MediaEvent, MediaSource, MediaSourceBuilder};
use reqwest::Client;
use reqwest::StatusCode;
use reqwest::header::HeaderMap;

use arc_swap::ArcSwap;
use futures::StreamExt;
use serde::Serialize;
use tokio::signal;
use tracing::{Level, error, info};

static FOLIA_URL: OnceLock<String> = OnceLock::new();
static FOLIA_TOKEN: OnceLock<String> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct CoverData {
    mime_type: String,
    data: String,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct StageLyricsRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lyric_source: Option<StageNavidromeLyricSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration_ms: Option<u128>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cover: Option<Arc<CoverData>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    position_ms: Option<u128>,
    #[serde(skip_serializing_if = "Option::is_none")]
    paused: Option<bool>,
}

pub static STAGE_LYRICS_SESSION: LazyLock<ArcSwap<StageLyricsClockRequest>> =
    LazyLock::new(|| ArcSwap::from_pointee(StageLyricsClockRequest::default()));

/// 直接储存所有变量
pub fn store_session(request: Arc<StageLyricsClockRequest>) {
    STAGE_LYRICS_SESSION.store(request);
}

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
    let source = MediaSourceBuilder::new().build().await?;
    let mut stream = source.event_stream().await?;

    while let Some(event) = stream.next().await {
        match event {
            MediaEvent::TrackChanged { player_name, track } => {
                let lyric_source = fetch_lyric(
                    track.title.clone(),
                    track.duration.map(|d| d.as_secs() as u64).unwrap_or(0),
                    track.artist.clone().join(" "),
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
                    artist: Some(track.artist.join(" ")),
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
