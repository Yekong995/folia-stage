use std::collections::HashMap;
use std::error::Error;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use aes::Aes128;
use ecb::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyInit, block_padding::Pkcs7};
use regex::Regex;
use reqwest::Client;
use reqwest::header::{COOKIE, HeaderMap, HeaderValue, REFERER, USER_AGENT};

const USER_AGENT_STR: &str = "Mozilla/5.0 (Linux; Android 9; PCT-AL10) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/70.0.3538.64 HuaweiBrowser/10.0.3.311 Mobile Safari/537.36";
const EAPI_KEY: [u8; 16] = *b"e82ckenh8dichen8";

type Aes128EcbEnc = ecb::Encryptor<Aes128>;
type Aes128EcbDec = ecb::Decryptor<Aes128>;

pub struct EapiHelper {
    client: Client,
}

/// EapiHelper 用于处理网易云音乐的 EAPI 请求
///
/// https://github.com/Widdit/now-playing-service/blob/master/src/main/java/com/widdit/nowplaying/service/netease/NeteaseMusicNewService.java
impl EapiHelper {
    /// 创建一个自带 Client 的实例（或用 with_client 复用全局 Client）
    pub fn new() -> Self {
        Self {
            client: Client::new(),
        }
    }

    /// 推荐：传入全局复用的 reqwest::Client（clone 成本极低）
    pub fn with_client(client: Client) -> Self {
        Self { client }
    }

    /// 对应 Java 的 post(String url, Map<String, String> data)
    pub async fn post(
        &self,
        url: &str,
        mut data: HashMap<String, String>,
    ) -> Result<String, Box<dyn Error>> {
        // 构建内层 header
        let rand_num: u32 = rand::random_range(0..1000);
        let request_id = format!("{}_{:04}", Self::get_current_total_milliseconds(), rand_num);

        let header: HashMap<&str, String> = HashMap::from([
            ("__csrf", String::new()),
            ("appver", "8.0.0".to_string()),
            ("buildver", Self::get_current_total_seconds().to_string()),
            ("channel", String::new()),
            ("deviceId", String::new()),
            ("mobilename", String::new()),
            ("resolution", "1920x1080".to_string()),
            ("os", "android".to_string()),
            ("osver", String::new()),
            ("requestId", request_id),
            ("versioncode", "140".to_string()),
            ("MUSIC_U", String::new()),
        ]);

        // 拼接 Cookie 并组装 HTTP 请求头
        let cookie_str = header
            .iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect::<Vec<_>>()
            .join("; ");

        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, HeaderValue::from_static(USER_AGENT_STR));
        headers.insert(REFERER, HeaderValue::from_static("https://music.163.com/"));
        headers.insert(COOKIE, HeaderValue::from_str(&cookie_str)?);

        // data.put("header", gson.toJson(header))
        data.insert("header".to_string(), serde_json::to_string(&header)?);

        // eApi 加密
        let encrypted_data = Self::e_api(url, &data)?;

        // url.replaceAll("\\w*api", "eapi")
        static API_RE: OnceLock<Regex> = OnceLock::new();
        let re = API_RE.get_or_init(|| Regex::new(r"\w*api").unwrap());
        let target_url = re.replace_all(url, "eapi");

        // 发送 x-www-form-urlencoded POST 请求
        let body = self
            .client
            .post(target_url.as_ref())
            .headers(headers)
            .form(&encrypted_data)
            .send()
            .await?
            .text()
            .await?;

        Ok(body)
    }

    fn get_current_total_seconds() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("SystemTime before UNIX EPOCH")
            .as_secs()
    }

    fn get_current_total_milliseconds() -> String {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("SystemTime before UNIX EPOCH")
            .as_millis()
            .to_string()
    }

    fn e_api(
        url: &str,
        data: &HashMap<String, String>,
    ) -> Result<HashMap<String, String>, Box<dyn Error>> {
        let clean_url = url
            .replace("https://interface3.music.163.com/e", "/")
            .replace("https://interface.music.163.com/e", "/");

        let text = serde_json::to_string(data)?;
        let message = format!("nobody{}use{}md5forencrypt", clean_url, text);
        let digest = Self::md5(message.as_bytes());
        let data_str = format!("{}-36cd479b6b5-{}-36cd479b6b5-{}", clean_url, text, digest);

        let encrypted = Self::aes_encrypt(data_str.as_bytes(), &EAPI_KEY)?;
        let params = Self::bytes_to_hex(&encrypted).to_uppercase();

        Ok(HashMap::from([("params".to_string(), params)]))
    }

    fn aes_encrypt(data: &[u8], key: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
        let cipher = Aes128EcbEnc::new_from_slice(key)
            .map_err(|_| "Invalid AES-128 key length (expected 16 bytes)")?;
        Ok(cipher.encrypt_padded_vec::<Pkcs7>(data))
    }

    pub fn decrypt(cipher_buffer: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
        let cipher = Aes128EcbDec::new(&EAPI_KEY.into());
        cipher
            .decrypt_padded_vec::<Pkcs7>(cipher_buffer)
            .map_err(|e| format!("Decrypt failed: {}", e).into())
    }

    fn md5(input: &[u8]) -> String {
        let digest = md5::compute(input);
        Self::bytes_to_hex(digest.as_ref())
    }

    fn bytes_to_hex(bytes: &[u8]) -> String {
        hex::encode(bytes)
    }
}
