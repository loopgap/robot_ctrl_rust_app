# JSON 工坊

> JSON 校验、格式化、压缩工具

## 功能概述

| 功能 | 说明 | 使用场景 |
|------|------|----------|
| 校验 | 语法检查与错误定位 | API 调试、配置检查 |
| 格式化 | 美化 JSON 输出 | 日志查看、代码审查 |
| 压缩 | 移除多余空白 | 数据传输、存储优化 |

## 功能详解

### JSON 校验

**检查项**:
- 语法正确性
- 引号匹配
- 括号匹配
- 数据类型有效性

**错误示例**:
```json
// ❌ 错误 JSON
{
  "name": "test",
  "value": 123,
  "items": [1, 2, 3  // 缺少 ]
}

// ✅ 正确 JSON
{
  "name": "test",
  "value": 123,
  "items": [1, 2, 3]
}
```

**错误输出**:
```
╔══════════════════════════════════════════╗
║  JSON Validation Failed                 ║
╠══════════════════════════════════════════╣
║  Error: Unexpected token at line 4     ║
║  Expected: ] or ,                       ║
║  Position: ... "items": [1, 2, 3█     ║
╚══════════════════════════════════════════╝
```

### JSON 格式化

**输入**:
```json
{"name":"admin","roles":["user","admin"],"config":{"timeout":30,"debug":true}}
```

**输出**:
```json
{
  "name": "admin",
  "roles": [
    "user",
    "admin"
  ],
  "config": {
    "timeout": 30,
    "debug": true
  }
}
```

### JSON 压缩

**输入**:
```json
{
  "name": "admin",
  "value": 123
}
```

**输出**:
```json
{"name":"admin","value":123}
```

## 使用方法

工具通过 `rust_tools_suite` 的 GUI 界面使用：在工具列表中打开「JSON 工坊」，选择校验 / 格式化 / 压缩操作，粘贴或导入 JSON 文本，即可查看结果并复制或另存。

> 注：`rust_tools_suite` 不提供按工具名调用的命令行子命令。CLI 仅保留 `EnterBootloader`、`Connect`、`Doctor` 三个运维子命令。

## 典型应用场景

### 场景 1: API 响应检查

将模拟 API 响应 `{"status":"ok","data":{"id":1,"name":"test"}}` 粘贴到输入框，执行格式化即可高亮层级查看。

### 场景 2: 配置文件验证

```json
// config.json
{
  "server": {
    "host": "localhost",
    "port": 8080
  },
  "database": {
    "url": "postgresql://localhost:5432/test",
    "pool_size": 10
  }
}
```

### 场景 3: 数据对比

分别格式化两个 JSON 文件后，对比其缩进一致的输出即可定位差异。

## 状态流转

```
○ 待处理 → ● 解析中 → ● 校验/格式化/压缩 → ● 验证成功 / ▲ 发现错误 → ● 已完成
```

## 技术细节

### 解析器特性

- 支持 UTF-8 编码
- 支持嵌套结构
- 支持所有 JSON 数据类型
- 支持 Unicode 转义

### 性能指标

| 指标 | 数值 |
|------|------|
| 最大输入大小 | 10 MB |
| 最大嵌套深度 | 100 层 |
| 处理速度 | ~1 MB/s |

## 相关工具

- [校验和工坊](checksum.md) - 数据校验
- [URL 编解码](url-codec.md) - URL 参数处理