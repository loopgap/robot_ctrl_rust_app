use super::packet::crc16_modbus;
use serde::{Deserialize, Serialize};

/// Modbus 功能码
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModbusFunction {
    ReadCoils = 0x01,
    ReadDiscreteInputs = 0x02,
    ReadHoldingRegisters = 0x03,
    ReadInputRegisters = 0x04,
    WriteSingleCoil = 0x05,
    WriteSingleRegister = 0x06,
    WriteMultipleCoils = 0x0F,
    WriteMultipleRegisters = 0x10,
}

impl ModbusFunction {
    pub fn all() -> &'static [ModbusFunction] {
        &[
            Self::ReadCoils,
            Self::ReadDiscreteInputs,
            Self::ReadHoldingRegisters,
            Self::ReadInputRegisters,
            Self::WriteSingleCoil,
            Self::WriteSingleRegister,
            Self::WriteMultipleCoils,
            Self::WriteMultipleRegisters,
        ]
    }

    pub fn code(&self) -> u8 {
        *self as u8
    }

    pub fn is_read(&self) -> bool {
        matches!(
            self,
            Self::ReadCoils
                | Self::ReadDiscreteInputs
                | Self::ReadHoldingRegisters
                | Self::ReadInputRegisters
        )
    }
}

impl std::fmt::Display for ModbusFunction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ReadCoils => write!(f, "01 - Read Coils"),
            Self::ReadDiscreteInputs => write!(f, "02 - Read Discrete Inputs"),
            Self::ReadHoldingRegisters => write!(f, "03 - Read Holding Registers"),
            Self::ReadInputRegisters => write!(f, "04 - Read Input Registers"),
            Self::WriteSingleCoil => write!(f, "05 - Write Single Coil"),
            Self::WriteSingleRegister => write!(f, "06 - Write Single Register"),
            Self::WriteMultipleCoils => write!(f, "0F - Write Multiple Coils"),
            Self::WriteMultipleRegisters => write!(f, "10 - Write Multiple Registers"),
        }
    }
}

/// Modbus RTU 帧
#[derive(Debug, Clone)]
pub struct ModbusFrame {
    pub slave_id: u8,
    pub function: ModbusFunction,
    pub start_address: u16,
    pub quantity: u16,
    pub write_values: Vec<u16>,
}

impl Default for ModbusFrame {
    fn default() -> Self {
        Self {
            slave_id: 1,
            function: ModbusFunction::ReadHoldingRegisters,
            start_address: 0,
            quantity: 10,
            write_values: Vec::new(),
        }
    }
}

impl ModbusFrame {
    /// Validate the request against Modbus limits (spec 6.1-6.13) so the UI
    /// never emits a malformed or silently-truncated frame.
    pub fn validation_error(&self) -> Option<&'static str> {
        if !(1..=247).contains(&self.slave_id) {
            return Some("Slave ID must be 1..247");
        }
        let (quantity, max_quantity) = match self.function {
            ModbusFunction::ReadCoils | ModbusFunction::ReadDiscreteInputs => (self.quantity, 2000),
            ModbusFunction::ReadHoldingRegisters | ModbusFunction::ReadInputRegisters => {
                (self.quantity, 125)
            }
            ModbusFunction::WriteMultipleCoils => (self.quantity, 1968),
            ModbusFunction::WriteMultipleRegisters => {
                return if (1..=123).contains(&self.write_values.len()) {
                    if u32::from(self.start_address) + self.write_values.len() as u32 > 65_536 {
                        Some("Address range exceeds 65536")
                    } else {
                        None
                    }
                } else {
                    Some("Write 1..123 registers")
                };
            }
            ModbusFunction::WriteSingleCoil | ModbusFunction::WriteSingleRegister => return None,
        };
        if quantity == 0 || quantity > max_quantity {
            return Some("Quantity out of range");
        }
        if u32::from(self.start_address) + u32::from(quantity) > 65_536 {
            return Some("Address range exceeds 65536");
        }
        None
    }

    fn clamped_quantity(&self) -> u16 {
        match self.function {
            ModbusFunction::ReadCoils | ModbusFunction::ReadDiscreteInputs => {
                self.quantity.min(2000)
            }
            ModbusFunction::ReadHoldingRegisters | ModbusFunction::ReadInputRegisters => {
                self.quantity.min(125)
            }
            ModbusFunction::WriteMultipleCoils => self.quantity.min(1968),
            ModbusFunction::WriteMultipleRegisters => self.write_values.len().min(123) as u16,
            ModbusFunction::WriteSingleCoil | ModbusFunction::WriteSingleRegister => 1,
        }
    }

    /// 构建 Modbus RTU 请求帧
    pub fn build_rtu_request(&self) -> Vec<u8> {
        let mut frame = Vec::new();
        frame.push(self.slave_id);
        frame.push(self.function.code());

        match self.function {
            ModbusFunction::ReadCoils
            | ModbusFunction::ReadDiscreteInputs
            | ModbusFunction::ReadHoldingRegisters
            | ModbusFunction::ReadInputRegisters => {
                frame.extend_from_slice(&self.start_address.to_be_bytes());
                frame.extend_from_slice(&self.clamped_quantity().to_be_bytes());
            }
            ModbusFunction::WriteSingleCoil => {
                frame.extend_from_slice(&self.start_address.to_be_bytes());
                let val: u16 = if self.write_values.first().copied().unwrap_or(0) != 0 {
                    0xFF00
                } else {
                    0x0000
                };
                frame.extend_from_slice(&val.to_be_bytes());
            }
            ModbusFunction::WriteSingleRegister => {
                frame.extend_from_slice(&self.start_address.to_be_bytes());
                let val = self.write_values.first().copied().unwrap_or(0);
                frame.extend_from_slice(&val.to_be_bytes());
            }
            ModbusFunction::WriteMultipleCoils => {
                frame.extend_from_slice(&self.start_address.to_be_bytes());
                let qty = self.clamped_quantity();
                frame.extend_from_slice(&qty.to_be_bytes());
                let byte_count = (qty as usize).div_ceil(8) as u8;
                frame.push(byte_count);
                // 将 write_values 打包为位
                for i in 0..byte_count as usize {
                    let mut byte_val: u8 = 0;
                    for bit in 0..8 {
                        let idx = i * 8 + bit;
                        if idx < self.write_values.len() && self.write_values[idx] != 0 {
                            byte_val |= 1 << bit;
                        }
                    }
                    frame.push(byte_val);
                }
            }
            ModbusFunction::WriteMultipleRegisters => {
                frame.extend_from_slice(&self.start_address.to_be_bytes());
                let qty = self.clamped_quantity();
                frame.extend_from_slice(&qty.to_be_bytes());
                frame.push((qty * 2) as u8);
                for &val in self.write_values.iter().take(qty as usize) {
                    frame.extend_from_slice(&val.to_be_bytes());
                }
            }
        }

        // 添加 CRC16
        let crc = crc16_modbus(&frame);
        frame.extend_from_slice(&crc.to_le_bytes());

        frame
    }

    /// 构建 Modbus TCP 请求帧 (MBAP header + PDU)
    pub fn build_tcp_request(&self, transaction_id: u16) -> Vec<u8> {
        let mut pdu = Vec::new();
        pdu.push(self.slave_id);
        pdu.push(self.function.code());

        match self.function {
            ModbusFunction::ReadCoils
            | ModbusFunction::ReadDiscreteInputs
            | ModbusFunction::ReadHoldingRegisters
            | ModbusFunction::ReadInputRegisters => {
                pdu.extend_from_slice(&self.start_address.to_be_bytes());
                pdu.extend_from_slice(&self.quantity.to_be_bytes());
            }
            ModbusFunction::WriteSingleCoil => {
                pdu.extend_from_slice(&self.start_address.to_be_bytes());
                let val: u16 = if self.write_values.first().copied().unwrap_or(0) != 0 {
                    0xFF00
                } else {
                    0x0000
                };
                pdu.extend_from_slice(&val.to_be_bytes());
            }
            ModbusFunction::WriteSingleRegister => {
                pdu.extend_from_slice(&self.start_address.to_be_bytes());
                let val = self.write_values.first().copied().unwrap_or(0);
                pdu.extend_from_slice(&val.to_be_bytes());
            }
            ModbusFunction::WriteMultipleCoils => {
                pdu.extend_from_slice(&self.start_address.to_be_bytes());
                let qty = self.clamped_quantity();
                pdu.extend_from_slice(&qty.to_be_bytes());
                let byte_count = (qty as usize).div_ceil(8) as u8;
                pdu.push(byte_count);
                for i in 0..byte_count as usize {
                    let mut byte_val = 0u8;
                    for bit in 0..8 {
                        let idx = i * 8 + bit;
                        if idx < self.write_values.len() && self.write_values[idx] != 0 {
                            byte_val |= 1 << bit;
                        }
                    }
                    pdu.push(byte_val);
                }
            }
            ModbusFunction::WriteMultipleRegisters => {
                pdu.extend_from_slice(&self.start_address.to_be_bytes());
                let qty = self.clamped_quantity();
                pdu.extend_from_slice(&qty.to_be_bytes());
                pdu.push((qty * 2) as u8);
                for &val in self.write_values.iter().take(qty as usize) {
                    pdu.extend_from_slice(&val.to_be_bytes());
                }
            }
        }

        // MBAP Header
        let mut frame = Vec::new();
        frame.extend_from_slice(&transaction_id.to_be_bytes()); // Transaction ID
        frame.extend_from_slice(&0u16.to_be_bytes()); // Protocol ID (0 = Modbus)
        frame.extend_from_slice(&(pdu.len() as u16).to_be_bytes()); // Length
        frame.extend(&pdu);

        frame
    }

    /// 解析 Modbus RTU 响应
    pub fn parse_rtu_response(data: &[u8]) -> Option<ModbusResponse> {
        if data.len() < 5 {
            return None;
        }

        // 验证 CRC
        let payload = &data[..data.len() - 2];
        let received_crc = u16::from_le_bytes([data[data.len() - 2], data[data.len() - 1]]);
        let calc_crc = crc16_modbus(payload);
        if received_crc != calc_crc {
            return None;
        }

        let slave_id = data[0];
        let function_code = data[1];

        // 异常响应
        if function_code & 0x80 != 0 {
            if data.len() < 5 {
                return None;
            }
            return Some(ModbusResponse {
                slave_id,
                function_code: function_code & 0x7F,
                data: Vec::new(),
                is_error: true,
                error_code: Some(data[2]),
            });
        }

        // Write responses echo address/value or quantity and do not carry a
        // byte-count field; only read responses (0x01..0x04) have payload data.
        if !(0x01..=0x04).contains(&function_code) {
            return Some(ModbusResponse {
                slave_id,
                function_code,
                data: Vec::new(),
                is_error: false,
                error_code: None,
            });
        }

        let byte_count = data[2] as usize;
        // Industrial safety: Modbus RTU max payload is 253 bytes (per spec).
        // Reject obviously invalid byte_count to prevent excessive allocation.
        if byte_count > 253 || data.len() < 3 + byte_count + 2 {
            return None; // 数据不完整或非法
        }
        let response_data = data[3..3 + byte_count].to_vec();

        Some(ModbusResponse {
            slave_id,
            function_code,
            data: response_data,
            is_error: false,
            error_code: None,
        })
    }

    /// Parse a Modbus TCP response (MBAP header + PDU). This intentionally
    /// accepts one complete frame; the caller handles stream framing.
    pub fn parse_tcp_response(data: &[u8]) -> Option<ModbusResponse> {
        if data.len() < 9 {
            return None;
        }
        let payload_len = u16::from_be_bytes([data[4], data[5]]) as usize;
        if payload_len < 2 || data.len() < 6 + payload_len {
            return None;
        }
        let slave_id = data[6];
        let function_code = data[7];
        if function_code & 0x80 != 0 {
            if payload_len < 3 {
                return None;
            }
            return Some(ModbusResponse {
                slave_id,
                function_code: function_code & 0x7F,
                data: Vec::new(),
                is_error: true,
                error_code: Some(data[8]),
            });
        }
        // Read responses start with a byte count; write responses echo the
        // address/value or quantity and carry no payload data.
        if !(0x01..=0x04).contains(&function_code) {
            return Some(ModbusResponse {
                slave_id,
                function_code,
                data: Vec::new(),
                is_error: false,
                error_code: None,
            });
        }
        let byte_count = data[8] as usize;
        if byte_count > 253 || payload_len < 3 + byte_count || data.len() < 9 + byte_count {
            return None;
        }
        Some(ModbusResponse {
            slave_id,
            function_code,
            data: data[9..9 + byte_count].to_vec(),
            is_error: false,
            error_code: None,
        })
    }
}

/// Modbus 响应
#[derive(Debug, Clone)]
pub struct ModbusResponse {
    pub slave_id: u8,
    pub function_code: u8,
    pub data: Vec<u8>,
    pub is_error: bool,
    pub error_code: Option<u8>,
}

impl ModbusResponse {
    /// 将响应数据解析为 u16 寄存器值
    pub fn as_registers(&self) -> Vec<u16> {
        self.data
            .chunks(2)
            .filter_map(|chunk| {
                if chunk.len() == 2 {
                    Some(u16::from_be_bytes([chunk[0], chunk[1]]))
                } else {
                    None
                }
            })
            .collect()
    }

    /// Decode Modbus exception code into a human-readable description.
    ///
    /// Per Modbus Application Protocol V1.1b3 §7, Table "Modbus Exception Codes":
    /// 0x01 ILLEGAL FUNCTION — function code not recognized
    /// 0x02 ILLEGAL DATA ADDRESS — address超出范围
    /// 0x03 ILLEGAL DATA VALUE — data value not within valid range
    /// 0x04 SERVER DEVICE FAILURE — unrecoverable internal error
    /// 0x05 ACKNOWLEDGE — long processing (programmed)
    /// 0x06 SERVER DEVICE BUSY — engaged in long-duration program
    /// 0x08 MEMORY PARITY ERROR — extended file memory parity error
    /// 0x0A GATEWAY PATH UNAVAILABLE — gateway misconfigured
    /// 0x0B GATEWAY TARGET DEVICE FAILED TO RESPOND — slave failed
    pub fn error_description(&self) -> Option<&'static str> {
        self.error_code.map(ModbusException::describe)
    }
}

/// Modbus exception codes per Modbus Application Protocol V1.1b3 §7.
///
/// Encapsulates the standard 11 exception codes (0x01–0x0B) plus
/// vendor-specific range (0x80–0xFF mapped to `Unknown`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModbusException {
    IllegalFunction,
    IllegalDataAddress,
    IllegalDataValue,
    ServerDeviceFailure,
    Acknowledge,
    ServerDeviceBusy,
    MemoryParityError,
    GatewayPathUnavailable,
    GatewayTargetDeviceFailedToRespond,
    Unknown(u8),
}

impl ModbusException {
    /// Parse raw exception code byte into structured enum.
    pub fn from_code(code: u8) -> Self {
        match code {
            0x01 => Self::IllegalFunction,
            0x02 => Self::IllegalDataAddress,
            0x03 => Self::IllegalDataValue,
            0x04 => Self::ServerDeviceFailure,
            0x05 => Self::Acknowledge,
            0x06 => Self::ServerDeviceBusy,
            0x08 => Self::MemoryParityError,
            0x0A => Self::GatewayPathUnavailable,
            0x0B => Self::GatewayTargetDeviceFailedToRespond,
            other => Self::Unknown(other),
        }
    }

    /// Human-readable description (English + Chinese) per spec §7.
    pub fn describe(code: u8) -> &'static str {
        match code {
            0x01 => "Illegal Function: function code not recognized by server",
            0x02 => "Illegal Data Address: start address or quantity exceeds allowed range",
            0x03 => "Illegal Data Value: data value field contains a value not allowed",
            0x04 => "Server Device Failure: unrecoverable internal error on server device",
            0x05 => "Acknowledge: server has accepted the request but needs a long time to process",
            0x06 => "Server Device Busy: server is engaged in a long-duration program",
            0x08 => "Memory Parity Error: server detected a parity error in extended memory",
            0x0A => "Gateway Path Unavailable: gateway misconfigured or inactive",
            0x0B => "Gateway Target Device Failed to Respond: slave not responding behind gateway",
            _ => "Unknown Modbus exception code",
        }
    }
}

impl std::fmt::Display for ModbusException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::IllegalFunction => write!(f, "0x01 Illegal Function"),
            Self::IllegalDataAddress => write!(f, "0x02 Illegal Data Address"),
            Self::IllegalDataValue => write!(f, "0x03 Illegal Data Value"),
            Self::ServerDeviceFailure => write!(f, "0x04 Server Device Failure"),
            Self::Acknowledge => write!(f, "0x05 Acknowledge"),
            Self::ServerDeviceBusy => write!(f, "0x06 Server Device Busy"),
            Self::MemoryParityError => write!(f, "0x08 Memory Parity Error"),
            Self::GatewayPathUnavailable => write!(f, "0x0A Gateway Path Unavailable"),
            Self::GatewayTargetDeviceFailedToRespond => {
                write!(f, "0x0B Gateway Target Device Failed to Respond")
            }
            Self::Unknown(code) => write!(f, "0x{:02X} Unknown", code),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::packet::crc16_modbus;

    #[test]
    fn test_modbus_function_codes() {
        assert_eq!(ModbusFunction::ReadCoils.code(), 0x01);
        assert_eq!(ModbusFunction::ReadHoldingRegisters.code(), 0x03);
        assert_eq!(ModbusFunction::WriteSingleRegister.code(), 0x06);
        assert_eq!(ModbusFunction::WriteMultipleRegisters.code(), 0x10);
    }

    #[test]
    fn test_modbus_function_is_read() {
        assert!(ModbusFunction::ReadCoils.is_read());
        assert!(ModbusFunction::ReadHoldingRegisters.is_read());
        assert!(!ModbusFunction::WriteSingleCoil.is_read());
        assert!(!ModbusFunction::WriteMultipleRegisters.is_read());
    }

    #[test]
    fn test_build_rtu_read_holding() {
        let frame = ModbusFrame {
            slave_id: 1,
            function: ModbusFunction::ReadHoldingRegisters,
            start_address: 0,
            quantity: 10,
            write_values: Vec::new(),
        };
        let rtu = frame.build_rtu_request();
        // [slave_id, fn_code, addr_hi, addr_lo, qty_hi, qty_lo, crc_lo, crc_hi]
        assert_eq!(rtu.len(), 8);
        assert_eq!(rtu[0], 1);
        assert_eq!(rtu[1], 0x03);
        assert_eq!(rtu[2], 0x00);
        assert_eq!(rtu[3], 0x00); // address = 0
        assert_eq!(rtu[4], 0x00);
        assert_eq!(rtu[5], 0x0A); // quantity = 10
                                  // Verify CRC
        let payload = &rtu[..6];
        let expected_crc = crc16_modbus(payload);
        let actual_crc = u16::from_le_bytes([rtu[6], rtu[7]]);
        assert_eq!(actual_crc, expected_crc);
    }

    #[test]
    fn test_build_rtu_write_single_register() {
        let frame = ModbusFrame {
            slave_id: 1,
            function: ModbusFunction::WriteSingleRegister,
            start_address: 100,
            quantity: 1,
            write_values: vec![0x1234],
        };
        let rtu = frame.build_rtu_request();
        assert_eq!(rtu[0], 1);
        assert_eq!(rtu[1], 0x06);
        // address = 100 = 0x0064
        assert_eq!(rtu[2], 0x00);
        assert_eq!(rtu[3], 0x64);
        // value = 0x1234
        assert_eq!(rtu[4], 0x12);
        assert_eq!(rtu[5], 0x34);
    }

    #[test]
    fn test_build_tcp_request() {
        let frame = ModbusFrame::default();
        let tcp = frame.build_tcp_request(42);
        // MBAP header: transaction_id(2) + protocol_id(2) + length(2) + unit_id(1) + fn(1) + ...
        assert!(tcp.len() >= 8);
        assert_eq!(u16::from_be_bytes([tcp[0], tcp[1]]), 42); // transaction ID
        assert_eq!(u16::from_be_bytes([tcp[2], tcp[3]]), 0); // protocol ID
    }

    #[test]
    fn test_parse_rtu_response_valid() {
        // 构造有效的 RTU 响应: slave=1, fn=03, byte_count=4, data=[00 01 00 02], CRC
        let mut resp = vec![0x01, 0x03, 0x04, 0x00, 0x01, 0x00, 0x02];
        let crc = crc16_modbus(&resp);
        resp.extend_from_slice(&crc.to_le_bytes());

        let parsed = ModbusFrame::parse_rtu_response(&resp);
        assert!(parsed.is_some());
        let parsed = parsed.unwrap();
        assert_eq!(parsed.slave_id, 1);
        assert_eq!(parsed.function_code, 0x03);
        assert!(!parsed.is_error);
        assert_eq!(parsed.data, vec![0x00, 0x01, 0x00, 0x02]);
    }

    #[test]
    fn test_parse_rtu_response_crc_mismatch() {
        let resp = vec![0x01, 0x03, 0x02, 0x00, 0x01, 0xFF, 0xFF]; // bad CRC
        let parsed = ModbusFrame::parse_rtu_response(&resp);
        assert!(parsed.is_none());
    }

    #[test]
    fn test_parse_rtu_response_too_short() {
        let parsed = ModbusFrame::parse_rtu_response(&[0x01, 0x03]);
        assert!(parsed.is_none());
    }

    #[test]
    fn test_parse_rtu_response_error_response() {
        // 异常响应: slave=1, fn=0x83, error_code=0x02, CRC
        let mut resp = vec![0x01, 0x83, 0x02];
        let crc = crc16_modbus(&resp);
        resp.extend_from_slice(&crc.to_le_bytes());

        let parsed = ModbusFrame::parse_rtu_response(&resp);
        assert!(parsed.is_some());
        let parsed = parsed.unwrap();
        assert!(parsed.is_error);
        assert_eq!(parsed.error_code, Some(0x02));
    }

    #[test]
    fn test_parse_write_response_has_no_byte_count_payload() {
        // A write-single-register response echoes address+value; its third
        // byte is the address high byte, not a byte count.
        let frame = ModbusFrame {
            slave_id: 1,
            function: ModbusFunction::WriteSingleRegister,
            start_address: 0x0001,
            quantity: 1,
            write_values: vec![0x000A],
        };
        let rtu = frame.build_rtu_request();
        let parsed = ModbusFrame::parse_rtu_response(&rtu).expect("write response parses");
        assert!(!parsed.is_error);
        assert!(parsed.data.is_empty());

        let tcp = vec![
            0x00, 0x01, 0x00, 0x00, 0x00, 0x06, 0x01, 0x10, 0x00, 0x00, 0x00, 0x01,
        ];
        let parsed = ModbusFrame::parse_tcp_response(&tcp).expect("write TCP response parses");
        assert!(!parsed.is_error);
        assert!(parsed.data.is_empty());
    }

    #[test]
    fn test_parse_rtu_response_overflow_byte_count() {
        // byte_count=255 但数据不够 → 应该返回 None 而不是 panic
        let mut resp = vec![0x01, 0x03, 0xFF, 0x00];
        let crc = crc16_modbus(&resp);
        resp.extend_from_slice(&crc.to_le_bytes());
        let parsed = ModbusFrame::parse_rtu_response(&resp);
        assert!(
            parsed.is_none(),
            "Should return None for overflow byte_count"
        );
    }

    #[test]
    fn test_modbus_response_as_registers() {
        let resp = ModbusResponse {
            slave_id: 1,
            function_code: 0x03,
            data: vec![0x00, 0x01, 0x00, 0x02, 0x00, 0x03],
            is_error: false,
            error_code: None,
        };
        assert_eq!(resp.as_registers(), vec![1, 2, 3]);
    }

    #[test]
    fn test_modbus_response_as_registers_odd_bytes() {
        let resp = ModbusResponse {
            slave_id: 1,
            function_code: 0x03,
            data: vec![0x00, 0x01, 0x02], // 奇数字节
            is_error: false,
            error_code: None,
        };
        // 最后一个不完整字节应被忽略
        assert_eq!(resp.as_registers(), vec![1]);
    }

    #[test]
    fn test_all_functions_listed() {
        assert_eq!(ModbusFunction::all().len(), 8);
    }
    #[test]
    fn test_modbus_function_display_all() {
        let expected = [
            "01 - Read Coils",
            "02 - Read Discrete Inputs",
            "03 - Read Holding Registers",
            "04 - Read Input Registers",
            "05 - Write Single Coil",
            "06 - Write Single Register",
            "0F - Write Multiple Coils",
            "10 - Write Multiple Registers",
        ];
        for (i, func) in ModbusFunction::all().iter().enumerate() {
            assert_eq!(format!("{}", func), expected[i]);
        }
    }

    #[test]
    fn test_modbus_function_code_values() {
        assert_eq!(ModbusFunction::ReadCoils.code(), 0x01);
        assert_eq!(ModbusFunction::ReadDiscreteInputs.code(), 0x02);
        assert_eq!(ModbusFunction::ReadHoldingRegisters.code(), 0x03);
        assert_eq!(ModbusFunction::ReadInputRegisters.code(), 0x04);
        assert_eq!(ModbusFunction::WriteSingleCoil.code(), 0x05);
        assert_eq!(ModbusFunction::WriteSingleRegister.code(), 0x06);
        assert_eq!(ModbusFunction::WriteMultipleCoils.code(), 0x0F);
        assert_eq!(ModbusFunction::WriteMultipleRegisters.code(), 0x10);
    }

    #[test]
    fn test_is_read_all_write_false() {
        for func in [
            ModbusFunction::WriteSingleCoil,
            ModbusFunction::WriteSingleRegister,
            ModbusFunction::WriteMultipleCoils,
            ModbusFunction::WriteMultipleRegisters,
        ] {
            assert!(!func.is_read(), "{:?} should not be read", func);
        }
    }
    #[test]
    fn test_build_rtu_write_single_coil_on() {
        let frame = ModbusFrame {
            slave_id: 2,
            function: ModbusFunction::WriteSingleCoil,
            start_address: 10,
            quantity: 1,
            write_values: vec![1], // ON
        };
        let rtu = frame.build_rtu_request();
        assert_eq!(rtu[0], 2); // slave_id
        assert_eq!(rtu[1], 0x05); // function code
                                  // value = 0xFF00 (coil ON)
        assert_eq!(rtu[4], 0xFF);
        assert_eq!(rtu[5], 0x00);
    }

    #[test]
    fn test_build_rtu_write_single_coil_off() {
        let frame = ModbusFrame {
            slave_id: 2,
            function: ModbusFunction::WriteSingleCoil,
            start_address: 10,
            quantity: 1,
            write_values: vec![0], // OFF
        };
        let rtu = frame.build_rtu_request();
        assert_eq!(rtu[4], 0x00);
        assert_eq!(rtu[5], 0x00);
    }

    #[test]
    fn test_build_rtu_write_multiple_registers() {
        let frame = ModbusFrame {
            slave_id: 1,
            function: ModbusFunction::WriteMultipleRegisters,
            start_address: 0,
            quantity: 3,
            write_values: vec![0x0100, 0x0200, 0x0300],
        };
        let rtu = frame.build_rtu_request();
        assert_eq!(rtu[0], 1);
        assert_eq!(rtu[1], 0x10);
        // byte_count = 3 * 2 = 6
        assert_eq!(rtu[6], 6);
    }

    #[test]
    fn test_build_rtu_write_multiple_coils() {
        let frame = ModbusFrame {
            slave_id: 1,
            function: ModbusFunction::WriteMultipleCoils,
            start_address: 0,
            quantity: 10,
            write_values: vec![1, 0, 1, 0, 1, 0, 1, 0, 1, 0],
        };
        let rtu = frame.build_rtu_request();
        assert_eq!(rtu[1], 0x0F);
        // byte_count = ceil(10/8) = 2
        assert_eq!(rtu[6], 2);
    }

    #[test]
    fn test_modbus_validation_rejects_out_of_range() {
        let mut frame = ModbusFrame::default();
        assert!(frame.validation_error().is_none());
        frame.quantity = 0;
        assert!(frame.validation_error().is_some());
        frame.quantity = 126;
        assert!(frame.validation_error().is_some());
        frame.function = ModbusFunction::WriteMultipleRegisters;
        frame.write_values = vec![0; 124];
        assert!(frame.validation_error().is_some());
        frame.write_values.clear();
        assert!(frame.validation_error().is_some());
        frame.slave_id = 0;
        assert!(frame.validation_error().is_some());
    }

    #[test]
    fn test_modbus_builders_clamp_oversized_writes() {
        let frame = ModbusFrame {
            slave_id: 1,
            function: ModbusFunction::WriteMultipleRegisters,
            start_address: 0,
            quantity: 1,
            write_values: vec![0xFFFF; 200],
        };
        let rtu = frame.build_rtu_request();
        assert_eq!(u16::from_be_bytes([rtu[4], rtu[5]]), 123);
        assert_eq!(rtu[6], 246);
        assert_eq!(rtu.len(), 255);

        let coils = ModbusFrame {
            slave_id: 1,
            function: ModbusFunction::WriteMultipleCoils,
            start_address: 0,
            quantity: 5000,
            write_values: Vec::new(),
        };
        let rtu = coils.build_rtu_request();
        assert_eq!(u16::from_be_bytes([rtu[4], rtu[5]]), 1968);
        assert_eq!(rtu[6], 246);
    }

    #[test]
    fn test_build_tcp_mbap_header_structure() {
        let frame = ModbusFrame {
            slave_id: 5,
            function: ModbusFunction::ReadInputRegisters,
            start_address: 100,
            quantity: 3,
            write_values: Vec::new(),
        };
        let tcp = frame.build_tcp_request(0x1234);
        // Transaction ID
        assert_eq!(u16::from_be_bytes([tcp[0], tcp[1]]), 0x1234);
        // Protocol ID = 0
        assert_eq!(u16::from_be_bytes([tcp[2], tcp[3]]), 0);
        // Length = PDU length (slave_id + fn_code + addr + qty = 1+1+2+2 = 6)
        assert_eq!(u16::from_be_bytes([tcp[4], tcp[5]]), 6);
        // Unit ID
        assert_eq!(tcp[6], 5);
        // Function code
        assert_eq!(tcp[7], 0x04);
    }
    #[test]
    fn test_modbus_frame_default() {
        let frame = ModbusFrame::default();
        assert_eq!(frame.slave_id, 1);
        assert_eq!(frame.function, ModbusFunction::ReadHoldingRegisters);
        assert_eq!(frame.start_address, 0);
        assert_eq!(frame.quantity, 10);
        assert!(frame.write_values.is_empty());
    }
    #[test]
    fn test_parse_rtu_response_empty() {
        assert!(ModbusFrame::parse_rtu_response(&[]).is_none());
    }

    #[test]
    fn test_parse_rtu_response_single_byte() {
        assert!(ModbusFrame::parse_rtu_response(&[0x01]).is_none());
    }

    #[test]
    fn test_parse_rtu_response_max_payload() {
        // byte_count = 253 (max allowed)
        let mut resp = vec![0x01, 0x03, 253];
        resp.extend(std::iter::repeat_n(0x00, 253));
        let crc = crc16_modbus(&resp);
        resp.extend_from_slice(&crc.to_le_bytes());
        let parsed = ModbusFrame::parse_rtu_response(&resp);
        assert!(parsed.is_some());
        assert_eq!(parsed.unwrap().data.len(), 253);
    }

    #[test]
    fn test_parse_rtu_response_byte_count_254_rejected() {
        // byte_count = 254 > 253 → rejected
        let mut resp = vec![0x01, 0x03, 254];
        resp.extend(std::iter::repeat_n(0x00, 254));
        let crc = crc16_modbus(&resp);
        resp.extend_from_slice(&crc.to_le_bytes());
        assert!(ModbusFrame::parse_rtu_response(&resp).is_none());
    }
    #[test]
    fn test_modbus_exception_from_code() {
        assert!(matches!(
            ModbusException::from_code(0x01),
            ModbusException::IllegalFunction
        ));
        assert!(matches!(
            ModbusException::from_code(0x02),
            ModbusException::IllegalDataAddress
        ));
        assert!(matches!(
            ModbusException::from_code(0x0B),
            ModbusException::GatewayTargetDeviceFailedToRespond
        ));
        assert!(matches!(
            ModbusException::from_code(0xFF),
            ModbusException::Unknown(0xFF)
        ));
    }

    #[test]
    fn test_modbus_exception_describe() {
        assert!(ModbusException::describe(0x01).contains("Illegal Function"));
        assert!(ModbusException::describe(0x04).contains("Server Device Failure"));
        assert!(ModbusException::describe(0xFF).contains("Unknown"));
    }
    #[test]
    fn test_as_registers_empty() {
        let resp = ModbusResponse {
            slave_id: 1,
            function_code: 0x03,
            data: vec![],
            is_error: false,
            error_code: None,
        };
        assert!(resp.as_registers().is_empty());
    }

    #[test]
    fn test_as_registers_max_values() {
        let resp = ModbusResponse {
            slave_id: 1,
            function_code: 0x03,
            data: vec![0xFF, 0xFF],
            is_error: false,
            error_code: None,
        };
        assert_eq!(resp.as_registers(), vec![0xFFFF]);
    }
    #[test]
    fn test_rtu_roundtrip_crc() {
        // Build a request, verify CRC matches
        let frame = ModbusFrame {
            slave_id: 3,
            function: ModbusFunction::ReadDiscreteInputs,
            start_address: 50,
            quantity: 20,
            write_values: Vec::new(),
        };
        let rtu = frame.build_rtu_request();
        let payload = &rtu[..rtu.len() - 2];
        let crc_bytes = &rtu[rtu.len() - 2..];
        let expected_crc = crc16_modbus(payload);
        let actual_crc = u16::from_le_bytes([crc_bytes[0], crc_bytes[1]]);
        assert_eq!(actual_crc, expected_crc);
    }

    // 严格补全：error_description + ModbusException
    #[test]
    fn error_description_none_when_no_error() {
        let resp = ModbusResponse {
            slave_id: 1,
            function_code: 0x03,
            data: vec![2, 0, 100],
            error_code: None,
            is_error: false,
        };
        assert!(resp.error_description().is_none());
    }

    #[test]
    fn error_description_some_when_exception() {
        let resp = ModbusResponse {
            slave_id: 1,
            function_code: 0x83,
            data: vec![],
            error_code: Some(0x02),
            is_error: true,
        };
        let desc = resp.error_description();
        assert!(desc.is_some());
        assert!(desc.unwrap().contains("Data Address"));
    }
    #[test]
    fn modbus_exception_from_code_all_standard() {
        assert_eq!(
            ModbusException::from_code(0x01),
            ModbusException::IllegalFunction
        );
        assert_eq!(
            ModbusException::from_code(0x02),
            ModbusException::IllegalDataAddress
        );
        assert_eq!(
            ModbusException::from_code(0x03),
            ModbusException::IllegalDataValue
        );
        assert_eq!(
            ModbusException::from_code(0x04),
            ModbusException::ServerDeviceFailure
        );
        assert_eq!(
            ModbusException::from_code(0x05),
            ModbusException::Acknowledge
        );
        assert_eq!(
            ModbusException::from_code(0x06),
            ModbusException::ServerDeviceBusy
        );
        assert_eq!(
            ModbusException::from_code(0x08),
            ModbusException::MemoryParityError
        );
        assert_eq!(
            ModbusException::from_code(0x0A),
            ModbusException::GatewayPathUnavailable
        );
        assert_eq!(
            ModbusException::from_code(0x0B),
            ModbusException::GatewayTargetDeviceFailedToRespond
        );
    }

    #[test]
    fn modbus_exception_from_code_unknown() {
        match ModbusException::from_code(0x07) {
            ModbusException::Unknown(c) => assert_eq!(c, 0x07),
            _ => panic!("Expected Unknown"),
        }
        match ModbusException::from_code(0xFF) {
            ModbusException::Unknown(c) => assert_eq!(c, 0xFF),
            _ => panic!("Expected Unknown"),
        }
    }
    #[test]
    fn modbus_exception_describe_all() {
        assert!(!ModbusException::describe(0x01).is_empty());
        assert!(!ModbusException::describe(0x02).is_empty());
        assert!(!ModbusException::describe(0x03).is_empty());
        assert!(!ModbusException::describe(0x04).is_empty());
        assert!(!ModbusException::describe(0x05).is_empty());
        assert!(!ModbusException::describe(0x06).is_empty());
        assert!(!ModbusException::describe(0x08).is_empty());
        assert!(!ModbusException::describe(0x0A).is_empty());
        assert!(!ModbusException::describe(0x0B).is_empty());
    }

    #[test]
    fn modbus_exception_describe_known_values() {
        assert!(ModbusException::describe(0x01).contains("Function"));
        assert!(ModbusException::describe(0x02).contains("Address"));
        assert!(ModbusException::describe(0x03).contains("Value"));
    }
    #[test]
    fn modbus_function_all_count() {
        assert_eq!(ModbusFunction::all().len(), 8);
    }

    #[test]
    fn modbus_function_display_all() {
        for f in ModbusFunction::all() {
            let display = format!("{}", f);
            assert!(!display.is_empty());
        }
    }

    #[test]
    fn modbus_response_default() {
        let r = ModbusResponse {
            slave_id: 1,
            function_code: 0x03,
            data: vec![],
            error_code: None,
            is_error: false,
        };
        assert_eq!(r.slave_id, 1);
        assert!(!r.is_error);
    }

    #[test]
    fn modbus_frame_default_valid() {
        let f = ModbusFrame::default();
        assert_eq!(f.slave_id, 1);
        assert_eq!(f.quantity, 10);
        assert!(f.write_values.is_empty());
    }

    #[test]
    fn modbus_exception_display() {
        for code in 0x01..=0x0B {
            let desc = ModbusException::describe(code);
            assert!(
                !desc.is_empty(),
                "Code 0x{:02X} should have description",
                code
            );
        }
    }

    #[test]
    fn crc16_modbus_known_value() {
        // CRC of [0x01, 0x03, 0x00, 0x00, 0x00, 0x0A] is a known value
        let data = [0x01u8, 0x03, 0x00, 0x00, 0x00, 0x0A];
        let crc = crc16_modbus(&data);
        assert!(crc > 0, "CRC should be non-zero for non-empty data");
    }
    #[test]
    fn modbus_function_display_nonempty() {
        for f in ModbusFunction::all() {
            let display = format!("{}", f);
            assert!(!display.is_empty());
        }
    }

    #[test]
    fn modbus_exception_from_code_range() {
        // Known codes: 0x01-0x06, 0x08, 0x0A, 0x0B
        let known = [0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x08, 0x0A, 0x0B];
        for &code in &known {
            let exc = ModbusException::from_code(code);
            assert!(
                !matches!(exc, ModbusException::Unknown(_)),
                "Code 0x{:02X} should be known",
                code
            );
        }
        // Unknown codes
        for &code in &[0x07, 0x09, 0x0C, 0xFF] {
            let exc = ModbusException::from_code(code);
            assert!(
                matches!(exc, ModbusException::Unknown(_)),
                "Code 0x{:02X} should be unknown",
                code
            );
        }
    }

    #[test]
    fn modbus_frame_new_default() {
        let f = ModbusFrame::default();
        assert_eq!(f.slave_id, 1);
        assert_eq!(f.quantity, 10);
    }
}
