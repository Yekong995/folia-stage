use std::error::Error;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use fastembed::{EmbeddingModel, TextEmbedding, TextInitOptions};
use tokio::task;

#[derive(Clone)]
pub struct Embedder {
    inner: Arc<Mutex<TextEmbedding>>,
}

impl Embedder {
    pub fn new() -> Result<Self, Box<dyn Error>> {
        let model = TextEmbedding::try_new(
            TextInitOptions::new(EmbeddingModel::MultilingualE5Base)
                .with_cache_dir(PathBuf::from("./.cache"))
                .with_show_download_progress(true)
                .with_intra_threads(4),
        )?;

        Ok(Self {
            inner: Arc::new(Mutex::new(model)),
        })
    }

    pub async fn embed_async(
        &self,
        texts: Vec<String>,
    ) -> Result<Vec<Vec<f32>>, Box<dyn Error + Send + Sync>> {
        let inner = Arc::clone(&self.inner);
        let embeddings = task::spawn_blocking(move || -> Result<Vec<Vec<f32>>, String> {
            let mut model = inner.lock().map_err(|_| "模型锁已损坏".to_string())?;
            model.embed(texts, None).map_err(|e| e.to_string())
        })
        .await??; // 第一个 ? 处理 JoinError，第二个 ? 处理业务 Error

        Ok(embeddings)
    }
}
