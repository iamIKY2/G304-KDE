use std::fmt;
use thiserror::Error;

pub const REPORT_ID_SHORT: u8 = 0x10;
pub const REPORT_ID_LONG: u8 = 0x11;
pub const SHORT_MSG_LEN: usize = 7;
pub const LONG_MSG_LEN: usize = 20;

/// Software ID placed in the low nibble of byte 3 so replies can be matched to our requests.
pub const SW_ID: u8 = 0x0A;

/// Well-known HID++ 2.0 feature IDs supported by Logitech G304 / G305 (WPID 0x4074).
pub mod feature_id {
    pub const ROOT: u16 = 0x0000;
    pub const FEATURE_SET: u16 = 0x0001;
    pub const BATTERY_STATUS: u16 = 0x1000;
    pub const BATTERY_VOLTAGE: u16 = 0x1001;
    pub const UNIFIED_BATTERY: u16 = 0x1004;
    pub const SPECIAL_KEYS_MSE_BUTTONS: u16 = 0x1B04;
    pub const WIRELESS_DEVICE_STATUS: u16 = 0x1D4B;
    pub const ADJUSTABLE_DPI: u16 = 0x2201;
    pub const REPORT_RATE: u16 = 0x8060;
    pub const COLOR_LED_EFFECTS: u16 = 0x8070;
    pub const ONBOARD_PROFILES: u16 = 0x8100;
    pub const MOUSE_BUTTON_SPY: u16 = 0x8110;
}

/// Control IDs (CIDs) used for the DPI button on Logitech G304/G305 and sibling G-series mice.
pub mod control_id {
    pub const DPI_CYCLE_ALT: u16 = 0x0056;
    pub const DPI_CHANGE: u16 = 0x00FC;
    pub const DPI_SWITCH: u16 = 0x00FD;

    pub fn is_dpi_cid(cid: u16) -> bool {
        matches!(cid, DPI_SWITCH | DPI_CHANGE | DPI_CYCLE_ALT)
    }
}

#[derive(Debug, Error)]
pub enum HidppError {
    #[error("Không tìm thấy chuột Logitech G304 (046d:4074 / 046d:c53f)")]
    DeviceNotFound,

    #[error("Không có quyền truy cập {path}. Hãy cài udev rule (scripts/install.sh) để dùng không cần sudo.")]
    PermissionDenied { path: String },

    #[error("Lỗi I/O hidraw: {0}")]
    Io(#[from] std::io::Error),

    #[error("Hết thời gian chờ phản hồi từ chuột G304 (chuột có thể đang ở chế độ ngủ — hãy di chuột hoặc bấm nút)")]
    Timeout,

    #[error("Chuột chưa hỗ trợ tính năng HID++ 0x{0:04X}")]
    FeatureNotSupported(u16),

    #[error("Lỗi giao thức HID++ 2.0 (mã 0x{code:02X}): {message}")]
    ProtocolError { code: u8, message: &'static str },

    #[error("Gói tin HID++ không hợp lệ")]
    InvalidPacket,
}

impl HidppError {
    pub fn from_hidpp20_code(code: u8) -> Self {
        let message = match code {
            0x00 => "No error",
            0x01 => "Unknown error",
            0x02 => "Invalid argument",
            0x03 => "Out of range",
            0x04 => "Hardware error",
            0x05 => "Logitech internal error",
            0x06 => "Invalid feature index",
            0x07 => "Invalid function ID",
            0x08 => "Busy",
            0x09 => "Unsupported",
            _ => "Unrecognized HID++ 2.0 error code",
        };
        Self::ProtocolError { code, message }
    }
}

/// A decoded HID++ 2.0 packet (short 7-byte or long 20-byte).
#[derive(Clone, PartialEq, Eq)]
pub struct HidppPacket {
    pub report_id: u8,
    pub device_index: u8,
    pub feature_index: u8,
    pub function_id: u8,
    pub sw_id: u8,
    pub params: [u8; 16],
    pub param_len: usize,
}

impl fmt::Debug for HidppPacket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "HidppPacket(rid=0x{:02X}, dev=0x{:02X}, feat=0x{:02X}, fn=0x{:X}, sw=0x{:X}, params={:02X?})",
            self.report_id,
            self.device_index,
            self.feature_index,
            self.function_id,
            self.sw_id,
            &self.params[..self.param_len]
        )
    }
}

impl HidppPacket {
    /// Build a 20-byte long HID++ 2.0 request (always accepted by HID++ 2.0 devices like G304).
    pub fn new_long(
        device_index: u8,
        feature_index: u8,
        function_id: u8,
        params: &[u8],
    ) -> Self {
        let mut buf = [0u8; 16];
        let copy_len = params.len().min(16);
        buf[..copy_len].copy_from_slice(&params[..copy_len]);
        Self {
            report_id: REPORT_ID_LONG,
            device_index,
            feature_index,
            function_id: function_id & 0x0F,
            sw_id: SW_ID & 0x0F,
            params: buf,
            param_len: 16,
        }
    }

    /// Build a 7-byte short HID++ 2.0 request (3 parameter bytes).
    pub fn new_short(
        device_index: u8,
        feature_index: u8,
        function_id: u8,
        params: &[u8],
    ) -> Self {
        let mut buf = [0u8; 16];
        let copy_len = params.len().min(3);
        buf[..copy_len].copy_from_slice(&params[..copy_len]);
        Self {
            report_id: REPORT_ID_SHORT,
            device_index,
            feature_index,
            function_id: function_id & 0x0F,
            sw_id: SW_ID & 0x0F,
            params: buf,
            param_len: 3,
        }
    }

    /// Encode packet to raw hidraw output bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let total = if self.report_id == REPORT_ID_SHORT {
            SHORT_MSG_LEN
        } else {
            LONG_MSG_LEN
        };
        let mut out = vec![0u8; total];
        out[0] = self.report_id;
        out[1] = self.device_index;
        out[2] = self.feature_index;
        out[3] = ((self.function_id & 0x0F) << 4) | (self.sw_id & 0x0F);
        let p_len = total - 4;
        out[4..].copy_from_slice(&self.params[..p_len]);
        out
    }

    /// Decode raw hidraw input bytes into an `HidppPacket`, ignoring non-HID++ reports (e.g. standard mouse movement reports).
    pub fn from_bytes(raw: &[u8]) -> Option<Self> {
        if raw.len() < SHORT_MSG_LEN {
            return None;
        }
        let report_id = raw[0];
        let param_len = match report_id {
            REPORT_ID_SHORT if raw.len() >= SHORT_MSG_LEN => 3,
            REPORT_ID_LONG if raw.len() >= LONG_MSG_LEN => 16,
            _ => return None,
        };
        let mut params = [0u8; 16];
        params[..param_len].copy_from_slice(&raw[4..4 + param_len]);
        Some(Self {
            report_id,
            device_index: raw[1],
            feature_index: raw[2],
            function_id: (raw[3] >> 4) & 0x0F,
            sw_id: raw[3] & 0x0F,
            params,
            param_len,
        })
    }

    /// Returns `Some(error_code)` if this packet is an HID++ 2.0 error reply for `(feature_index, function_id, sw_id)`.
    pub fn as_hidpp20_error(&self) -> Option<(u8, u8, u8, u8)> {
        if self.feature_index == 0xFF && self.param_len >= 2 {
            // Standard HID++ 2.0 error layout:
            // byte 2 = 0xFF, byte 3 = orig_feature_index, byte 4 = (orig_fn << 4) | orig_sw, byte 5 = error_code
            let orig_feature = (self.function_id << 4) | self.sw_id;
            let orig_fn = (self.params[0] >> 4) & 0x0F;
            let orig_sw = self.params[0] & 0x0F;
            let err_code = self.params[1];
            Some((orig_feature, orig_fn, orig_sw, err_code))
        } else {
            None
        }
    }

    /// Returns `Some(error_code)` if this packet is an HID++ 1.0 receiver error (e.g. device offline / resource error).
    pub fn as_hidpp10_error(&self) -> Option<u8> {
        if self.feature_index == 0x8F && self.param_len >= 2 {
            Some(self.params[1])
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_long_packet_roundtrip() {
        let pkt = HidppPacket::new_long(0x01, 0x08, 0x03, &[0x00, 0x06, 0x40]);
        let raw = pkt.to_bytes();
        assert_eq!(raw.len(), LONG_MSG_LEN);
        assert_eq!(raw[0], REPORT_ID_LONG);
        assert_eq!(raw[1], 0x01);
        assert_eq!(raw[2], 0x08);
        assert_eq!(raw[3], (0x03 << 4) | SW_ID);
        assert_eq!(&raw[4..7], &[0x00, 0x06, 0x40]);

        let decoded = HidppPacket::from_bytes(&raw).expect("valid long packet");
        assert_eq!(decoded, pkt);
    }

    #[test]
    fn decode_hidpp20_error() {
        let mut raw = [0u8; 20];
        raw[0] = REPORT_ID_LONG;
        raw[1] = 0x01;
        raw[2] = 0xFF;
        raw[3] = 0x08; // original feature index
        raw[4] = (0x03 << 4) | SW_ID; // original fn + sw
        raw[5] = 0x02; // Invalid argument
        let pkt = HidppPacket::from_bytes(&raw).unwrap();
        assert_eq!(pkt.as_hidpp20_error(), Some((0x08, 0x03, SW_ID, 0x02)));
    }

    #[test]
    fn ignore_non_hidpp_mouse_report() {
        let raw = [0x02, 0x00, 0x05, 0xFF, 0x00, 0x00, 0x00];
        assert!(HidppPacket::from_bytes(&raw).is_none());
    }
}
