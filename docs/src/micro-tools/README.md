# 工具套件 - 概述

> 面向实际交付场景的 Rust 桌面工具套件

## 项目简介

`rust_tools_suite` 是当前工作区唯一保留的聚合式 GUI 工具入口，默认构建包含 **11 款高频工具**（10 款文本/数据处理工具 + AT32 Bootloader 入口），全部支持双语界面和偏好持久化。

> 说明：默认特性为 `gui + jwt`，共 11 款工具；若使用 `--no-default-features --features gui` 关闭 `jwt`，则不含 JWT 解析工坊，共 10 款。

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
- **统一主题**: 深色工业风 + 蓝色强调色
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
