# MCP Server（stdio）

> 独立的 `robot_control_mcp` 可执行文件，通过标准输入/输出（stdio）提供 JSON-RPC。

## 边界

- MCP 不是网络服务。没有 TCP 端口、HTTP 监听或内置 Token 校验。
- GUI 不启动 MCP，也不共享 GUI 的实时状态。MCP 进程拥有独立的内存状态。
- `set_pid_params` 只修改 MCP 进程内的 PID 数值，不写串口、CAN、Modbus、USB 或任何硬件。
- 需要与 GUI 联动的实时控制，应使用 GUI 的串口/TCP/UDP/Modbus 页面；MCP 当前定位为只读工具与参数试验接口。

## 构建与启动

```powershell
cargo build -p robot_control_rust --bin robot_control_mcp
.\target\debug\robot_control_mcp.exe --version
.\target\debug\robot_control_mcp.exe --stdio
```

`--stdio` 由 MCP 客户端启动；直接运行会等待 stdin。MCP 协议日志不得写入 stdout，否则会破坏 JSON-RPC 帧。

Zed 配置示例见 `integrations/zed/robot-control-mcp/README.md`：

```json
{
  "context_servers": {
    "robot-control-mcp": {
      "command": "C:\\path\\to\\target\\debug\\robot_control_mcp.exe",
      "args": ["--stdio"]
    }
  }
}
```

## 工具

| 工具 | 行为 |
|------|------|
| `get_pid_params` | 返回内存中的 `kp/ki/kd/setpoint` |
| `set_pid_params` | 更新内存 PID，不驱动硬件 |
| `get_server_status` | 返回版本、运行模式、工具调用次数、缓存记录数和安全边界（`hardware_write_enabled=false`） |
| `get_robot_state` | 返回内存中的当前 `RobotState` |
| `get_state_history` | 返回最近的状态记录，最多 500 条 |
| `get_parsed_packets` | 返回最近解析的数据包，最多 200 个 |
| `suggest_params` | 返回内存中的 AI 建议 PID |

`get_server_status` 的 `request_count` 统计当前进程处理的工具调用，包含本次状态查询。`state_history_len` 和 `parsed_packets_len` 分别表示内存中的状态记录总数和已解析数据包总数，可超过单次查询的返回上限。

## 验证

```powershell
$exe = ".\target\debug\robot_control_mcp.exe"
$input = @(
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"smoke","version":"0.0.0"}}}',
  '{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}',
  '{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}',
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_server_status","arguments":{}}}'
)
$input | & $exe --stdio
```

stdout 应只包含 JSON-RPC 响应。新进程在上述示例中只调用了一次工具，因此 `request_count` 为 `1`，`runtime_mode` 为 `stdio`，`hardware_write_enabled` 为 `false`。
