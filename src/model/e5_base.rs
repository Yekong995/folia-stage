use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use fastembed::{
    InitOptionsUserDefined, Pooling, TextEmbedding, TokenizerFiles, UserDefinedEmbeddingModel,
};
use tokio::task;

#[derive(Clone)]
pub struct E5BaseInt8 {
    inner: Arc<Mutex<TextEmbedding>>,
    path: PathBuf,
}

impl E5BaseInt8 {
    /// 使用默认路径 (`./.cache/multilingual-e5-base-onnx-int8`) 创建并初始化模型实例
    ///
    /// # Example
    ///
    /// ```no_run
    /// async fn e5_default_model_test() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    ///     let model = E5BaseInt8::new()?;
    ///     let text_arr: Vec<String> = vec!["query: John".into(), "query: 约翰".into()];
    ///     let vectors = model.embed_async(text_arr).await?;
    ///     Ok(())
    /// }
    /// ```
    pub fn new() -> Result<Self, Box<dyn Error + Send + Sync>> {
        Self::with_path("./.cache/multilingual-e5-base-onnx-int8")
    }

    /// 指定基础目录创建并初始化模型实例
    ///
    /// 会自动在目标目录下查找 `multilingual-e5-base-onnx-int8` 文件夹
    ///
    /// # Example
    ///
    /// ```no_run
    /// async fn e5_customize_model_test() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    ///     let model = E5BaseInt8::with_path("./custom_cache")?;
    ///     let text_arr: Vec<String> = vec!["query: John".into(), "query: 约翰".into()];
    ///     let vectors = model.embed_async(text_arr).await?;
    ///     Ok(())
    /// }
    /// ```
    pub fn with_path(path: impl AsRef<Path>) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let model_path = path.as_ref().to_path_buf();

        let onnx_file = fs::read(model_path.join("model.onnx"))?;
        let tokenizer_files = TokenizerFiles {
            tokenizer_file: fs::read(model_path.join("tokenizer.json"))?,
            config_file: fs::read(model_path.join("config.json"))?,
            special_tokens_map_file: fs::read(model_path.join("special_tokens_map.json"))?,
            tokenizer_config_file: fs::read(model_path.join("tokenizer_config.json"))?,
        };

        let mut user_defined_model = UserDefinedEmbeddingModel::new(onnx_file, tokenizer_files);
        user_defined_model.pooling = Some(Pooling::Mean);

        let model = TextEmbedding::try_new_from_user_defined(
            user_defined_model,
            InitOptionsUserDefined::default(),
        )?;

        Ok(Self {
            inner: Arc::new(Mutex::new(model)),
            path: model_path,
        })
    }

    /// 获取当前加载的模型目录路径
    pub fn model_path(&self) -> &Path {
        &self.path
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

#[cfg(test)]
mod test {
    use crate::cosine_similarity;
    use crate::model::e5_base::E5BaseInt8;

    #[tokio::test]
    async fn e5_customize_model_test() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let model = E5BaseInt8::new().unwrap();
        let text_arr: Vec<String> = vec!["query: John".into(), "query: 约翰".into()];
        let vectors = model.embed_async(text_arr).await?;
        let result = cosine_similarity(&vectors[0], &vectors[1]);
        println!("{:.3}", result);

        Ok(())
    }
}
