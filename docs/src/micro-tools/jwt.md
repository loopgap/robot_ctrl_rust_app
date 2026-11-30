# JWT 解析工坊

> 快速查看 JWT Header/Payload，并支持可选的 HS256 / RS256 签名验签

## 功能概述

| 功能 | 说明 | 场景 |
|------|------|------|
| Header 解析 | Base64URL 解码并格式化 | 头部算法字段检查 |
| Payload 解析 | Base64URL 解码并格式化 | Claims 内容核验 |
| 可选验签 | 使用密钥/公钥校验 HS256 / RS256 签名 | Token 合法性与字段核验 |
| 错误提示 | 对格式和编码错误给出反馈 | 联调阶段快速定位 |
| 结果复制 | 一键复制 Header + Payload | 研发协作与问题记录 |

## 使用流程

1. 粘贴 JWT 字符串。
2. 点击解析，查看 Header 与 Payload。
3. 如需验签，填写密钥（HS256 用 secret，RS256 用 PEM 公钥/证书）后点击验签。
4. 复制结果用于联调记录。

## 注意事项

- 工具默认解析 Header/Payload；签名验签为可选操作，需显式提供密钥。
- JWT 解析与验签依赖 `jwt` 特性（默认构建启用）；`--no-default-features --features gui` 构建不包含本工具。
- 若 token 分段或编码异常，会在状态区给出错误提示。

## 相关工具

- [Base64 工坊](base64.md)
- [JSON 工坊](json.md)
