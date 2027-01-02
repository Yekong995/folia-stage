<p align="center">
  <img src="assets/folia-stage.png" width="100" alt="Folia Stage">
</p>

<h1 align="center">Folia Stage</h1>

<p align="center">自动匹配正在播放的歌曲，把歌词交给 Folia 渲染。</p>

<p align="center">
  <a href="https://github.com/Yekong995/folia-stage/releases/latest">下载最新版</a> ·
  <a href="#快速开始">快速开始</a> ·
  <a href="#模型">选择模型</a> ·
  <a href="https://github.com/Yekong995/folia-stage/issues">反馈问题</a>
</p>

Folia Stage 从系统媒体控件读取歌名、歌手、专辑和时长，同时在**网易云音乐、QQ 音乐和 LRCLIB** 中搜索歌词。它在本地用 Multilingual E5 模型辅助评分，选出最匹配的歌词，并将封面、播放进度和暂停状态同步给 Folia。

## 快速开始

1. 从 [Releases](https://github.com/Yekong995/folia-stage/releases/latest) 下载对应系统的压缩包并解压。Windows x64 选择以 `windows-x64.zip` 结尾的文件，Linux x64 选择以 `linux-x64.tar.gz` 结尾的文件。
2. 下载一套 [E5 模型](#模型)，将所需文件放在同一个目录中。
3. 先启动 **Folia**，再进入解压后存放可执行文件的目录，打开终端并运行下方的首次配置命令。
4. 选择「浏览本地文件」或「手动输入」，指定包含 `model.onnx` 的**文件夹**。保存后程序会继续启动，此时用桌面播放器播放一首歌即可。

| 平台 | 首次配置 | 以后启动 |
| --- | --- | --- |
| Windows（PowerShell） | `.\folia-stage.exe config` | `.\folia-stage.exe` |
| Linux | `./folia-stage config` | `./folia-stage` |

> [!NOTE]
> Linux 版仅做过初步测试，建议使用桌面播放器，避免以浏览器作为播放来源。解压后请将 `libonnxruntime.so` 与可执行文件放在一起。其他平台尚未验证。

## 模型

模型需单独下载，两种版本任选其一。

| 版本 | 适用场景 |
| --- | --- |
| [INT8 量化版](https://huggingface.co/Yekong1124/multilingual-e5-base-onnx-int8) | 体积较小，适合希望节省磁盘空间的用户。 |
| [官方 ONNX 版](https://huggingface.co/intfloat/multilingual-e5-base/tree/main/onnx) | 使用原始精度。下载 `onnx` 目录中的下列文件，模型权重选 `model.onnx`。 |

程序会直接从所选目录读取以下 5 个文件。

```text
model.onnx
config.json
tokenizer.json
tokenizer_config.json
special_tokens_map.json
```

### 切换模型

重新运行 `config` 可以更改保存的目录。若只想试用另一套模型，启动时指定 `--e5-model-path` 即可，原设置会保留。

```powershell
.\folia-stage.exe --e5-model-path "D:\Models\multilingual-e5-base\onnx"
```

```bash
./folia-stage --e5-model-path "$HOME/models/multilingual-e5-base/onnx"
```

路径优先级从高到低为命令行参数、`setting.json` 中的 `e5_model_path`、默认目录 `./.cache/multilingual-e5-base-onnx-int8`。配置文件和相对路径都以**启动命令所在的工作目录**为准。

## 常见问题

**找不到 Folia 连接文件？**

先确认 Folia 已启动，再检查连接文件。Windows 通常位于 `%APPDATA%\folia\stage\connection.json`。Linux 优先使用 `$XDG_RUNTIME_DIR/folia/stage.json`，仅在无法取得运行时目录时改用用户数据目录下的 `folia/connection.json`。

**换了播放器，歌词为什么没有切换？**

Folia Stage 会锁定第一个进入播放状态的播放器。暂停会保留锁定。要切换来源，请停止播放或退出原播放器，再让目标播放器开始播放。终端中的「锁定播放器」会显示当前来源。

**配置过模型，重启后仍提示找不到文件？**

检查当前目录是否有 `setting.json`，并确认模型目录下直接包含上面的 5 个文件。建议从固定目录启动，或用 `--e5-model-path` 直接指定绝对路径。

## 项目 Commit 规范

首行使用 `类型(范围): 简要说明`，范围可省略。补充说明与首行之间留一个空行。

```text
feat(config): 支持自定义模型目录
fix(linux): 修复找不到 Folia 连接文件的问题
docs: 补充模型配置示例
```

| 类型 | 用途 | 发布公告 |
| --- | --- | --- |
| `feat`、`fix` | 新增功能、修复问题 | 按类型展示 |
| `perf`、`refactor` | 性能优化、代码重构 | 按类型展示 |
| `docs`、`style`、`test` | 文档、格式、测试 | 默认跳过 |
| `chore`、`ci` | 日常维护、自动化流程 | 默认跳过 |

破坏性变更在类型或范围后加 `!`（如 `feat(api)!: 更改歌词接口`），或在提交页脚用 `BREAKING CHANGE:` 说明影响。此类提交会在公告中单独列出，具体规则见 [cliff.toml](cliff.toml)。
