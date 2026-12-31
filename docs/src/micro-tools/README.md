# 工具套件 - 概述

> 面向实际交付场景的 Rust 桌面工具套件

## 项目简介

`rust_tools_suite` 是当前工作区唯一保留的聚合式 GUI 工具入口，默认构建包含 **11 款高频工具**（10 款文本/数据处理工具 + AT32 Bootloader 入口），全部支持双语界面和偏好持久化。

默认启用 `gui`、`jwt` 和 `gpui`。Windows 默认打开 GPUI 工作台，可通过 `--classic` 直接进入完整编辑器。使用 `--no-default-features --features gui` 可构建包含 10 款工具的经典界面，省去 JWT 解析工坊。

## 串口自检

在仓库根目录运行以下命令。仅启用 `cli` 即可使用 `doctor` 子命令，也可将末尾的 `doctor` 换成 `--doctor`。

```powershell
cargo run -p rust_tools_suite --no-default-features --features cli -- doctor
```

自检列出系统识别到的串口，枚举失败时以非零状态码退出。Windows 版提示手动打开事件查看器，在“Windows 日志”的“系统”中查看相关错误。其他平台会尝试运行 `dmesg`，读取成功时最多显示 5 条相关错误，读取失败时提示无法访问内核日志。

## 串口连接

将 `COM3` 换成自检列出的端口，并按设备要求设置波特率。

```powershell
cargo run -p rust_tools_suite --no-default-features --features cli -- connect --port COM3 --baud 115200
```

也可省略 `connect`，直接传入 `--port` 和 `--baud`。波特率必须为正整数。标准输入连接到终端时，程序会提示选择缺少的参数。非交互模式下，两种写法都必须提供端口和波特率，缺少任一参数时程序会立即报错并以非零状态码退出。

## 工具清单

| 工具 | 功能 | 场景 |
|------|------|------|
| 校验和工坊 | CRC32/FNV1a-64/SHA256 | 接口联调、报文验签 |
| JSON 工坊 | JSON 校验/格式化/压缩 | 配置治理、跨环境分发 |
| 日志巡检 | 正则筛选、命中统计 | 故障定位、告警复核 |
| URL 编解码 | URL Encode/Decode | 参数透传、链接联调 |
| 时间戳转换 | Unix 时间戳互转 | 日志对时、链路回放 |
| Base64 工坊 | Base64 编解码 | Token 排障、二进制联调 |
| UUID 批量生成 | 批量 UUID 生成 | 测试数据、主键生成 |
| CSV 清洗工坊 | 列宽一致性检查、去重、输出复制 | 数据导入前预处理 |
| JWT 解析工坊 | Header/Payload 解析与可选 HS256/RS256 验签 | Token 联调与字段核验 |
| Regex 巡检工坊 | 正则匹配、命中统计、输出复制 | 日志筛选、规则回归 |
| AT32 Bootloader 入口 | 通过串口完成 AT32 应用认证与 Bootloader 复位 | 固件升级入口 |

## 技术特性

- **双语界面**: 中文 / English 实时切换
- **语言持久化**: 重启后自动恢复
- **闭环流程**: 输入 → 校验 → 执行 → 验证 → 导出
- **统一主题**: 浅色与深色模式
- **响应式布局**: 宽屏侧栏 + 紧凑模式抽屉

## 相关文档

- [校验和工坊](checksum.md)
- [JSON 工坊](json.md)
- [日志巡检](log-inspector.md)
- [URL 编解码](url-codec.md)
- [时间戳转换](time-converter.md)
- [Base64 工坊](base64.md)
- [UUID 生成器](uuid.md)
- [CSV 清洗工坊](csv.md)
- [JWT 解析工坊](jwt.md)
- [Regex 巡检工坊](regex.md)
- [工具套件架构说明](../tools-suite-architecture.md)
