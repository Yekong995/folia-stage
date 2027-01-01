# Folia-Stage

透过感知系统底层媒体控件元数据来抓取歌词，后推送给 Folia 渲染

理论上支持多平台，但尚未进行其他平台的测试，仅在 Windows 和 Linux 上测试

短暂在 Linux 平台测试过，但不要使用浏览器作为播放来源

## 模型

你需要自行下载一个小模型，这是本项目对歌词元数据评分的标准之一，这里推荐两个版本
它们的底层模型都一样只是量化和推理速度的不同，在评分的质量上差异也不大，请根据自己的设备选择

[infloat/multilingual-e5-base](https://huggingface.co/intfloat/multilingual-e5-base)

> [!NOTE]
>
> 这个是官方自己的模型，你需要将整个 onnx 文件夹下载下来

[Yekong1124/multilingual-e5-base-onnx-int8](https://huggingface.co/Yekong1124/multilingual-e5-base-onnx-int8)

> [!NOTE]
>
> 第二个模型是我自己量化的，文件体积会比原来的更小，并且量化后推理速度会更快，但稍微丢失部分质量，理论上与第一个相差无几

安装位置默认是 ./.cache/multilingual-e5-base-onnx-int8 你应该在该位置确认看到下列文件

现在可以透过命令行 folia-stage config 来进行配置自由指定安装位置

```
.cache
└─multilingual-e5-base-onnx-int8
    config.json
    model.onnx
    ort_config.json
    special_tokens_map.json
    tokenizer.json
    tokenizer_config.json
```

## 项目 Commit 规范

| Commit 类型        | 含义                     |
| ------------------ | ------------------------ |
| `fix:`             | 修复问题                 |
| `perf:`            | 性能优化                 |
| `feat:`            | 新增功能                 |
| `BREAKING CHANGE:` | 破坏性变更               |
| `docs:`            | 文档更新                 |
| `chore:`           | 日常维护                 |
| `refactor:`        | 代码重构                 |
| `style: `          | 代码格式调整，不改变逻辑 |
