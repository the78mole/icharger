//! Modbus requests in HID packets.
//!
//! Byte 0 is the length including itself, byte 1 the type of the frame, then
//! follows the Modbus PDU with big-endian registers. There is no checksum.

use crate::error::{Error, Result};
use crate::transport::{Packet, PACKET_SIZE};

/// Other types are log data that the charger sends unasked.
const FRAME_TYPE: u8 = 0x30;
const HEADER: usize = 2;
const EXCEPTION: u8 = 0x80;

pub const MAX_READ: u16 = 30;
pub const MAX_WRITE: usize = 28;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    /// Values the charger only reports.
    Input,
    /// Settings and orders.
    Holding,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Read { area: Area, address: u16, count: u16 },
    Write { address: u16, values: Vec<u16> },
}

const READ_HOLDING: u8 = 0x03;
const READ_INPUT: u8 = 0x04;
const WRITE: u8 = 0x10;

impl Request {
    fn function(&self) -> u8 {
        match self {
            Request::Read {
                area: Area::Holding, ..
            } => READ_HOLDING,
            Request::Read { area: Area::Input, .. } => READ_INPUT,
            Request::Write { .. } => WRITE,
        }
    }

    pub fn encode(&self) -> Packet {
        let mut pdu = vec![self.function()];
        match self {
            Request::Read { address, count, .. } => {
                assert!((1..=MAX_READ).contains(count), "a read has 1 to {MAX_READ} registers");
                pdu.extend(address.to_be_bytes());
                pdu.extend(count.to_be_bytes());
            }
            Request::Write { address, values } => {
                assert!(
                    (1..=MAX_WRITE).contains(&values.len()),
                    "a write has 1 to {MAX_WRITE} registers"
                );
                pdu.extend(address.to_be_bytes());
                pdu.extend((values.len() as u16).to_be_bytes());
                pdu.push(2 * values.len() as u8);
                pdu.extend(values.iter().flat_map(|value| value.to_be_bytes()));
            }
        }
        packet(&pdu)
    }

    /// Reads a request, as the charger does. Only the simulated one needs it.
    pub fn decode(packet: &Packet) -> Option<Request> {
        let pdu = pdu(packet)?;
        let word = |at: usize| Some(u16::from_be_bytes([*pdu.get(at)?, *pdu.get(at + 1)?]));
        let address = word(1)?;
        let count = word(3)?;
        match *pdu.first()? {
            READ_HOLDING => Some(Request::Read {
                area: Area::Holding,
                address,
                count,
            }),
            READ_INPUT => Some(Request::Read {
                area: Area::Input,
                address,
                count,
            }),
            WRITE => {
                let data = pdu.get(6..6 + 2 * usize::from(count))?;
                Some(Request::Write {
                    address,
                    values: words(data),
                })
            }
            _ => None,
        }
    }

    /// The registers of the answer, empty for a write. `None` if the packet
    /// does not belong to this request.
    pub fn answer(&self, packet: &Packet) -> Option<Result<Vec<u16>>> {
        let pdu = pdu(packet)?;
        let function = *pdu.first()?;
        if function == self.function() | EXCEPTION {
            return Some(Err(Error::Refused { code: *pdu.get(1)? }));
        }
        if function != self.function() {
            return None;
        }
        match self {
            Request::Read { count, .. } => {
                let length = 2 * usize::from(*count);
                let data = pdu.get(2..2 + length)?;
                (usize::from(pdu[1]) == length).then(|| Ok(words(data)))
            }
            Request::Write { address, values } => {
                let expected = [address.to_be_bytes(), (values.len() as u16).to_be_bytes()].concat();
                (pdu.get(1..5)? == expected).then(|| Ok(Vec::new()))
            }
        }
    }
}

/// Answer of the charger. Only the simulated one needs it.
pub fn encode_answer(request: &Request, result: std::result::Result<Vec<u16>, u8>) -> Packet {
    let mut pdu = vec![request.function()];
    match (result, request) {
        (Err(code), _) => {
            pdu[0] |= EXCEPTION;
            pdu.push(code);
        }
        (Ok(values), Request::Read { .. }) => {
            pdu.push(2 * values.len() as u8);
            pdu.extend(values.iter().flat_map(|value| value.to_be_bytes()));
        }
        (Ok(_), Request::Write { address, values }) => {
            pdu.extend(address.to_be_bytes());
            pdu.extend((values.len() as u16).to_be_bytes());
        }
    }
    packet(&pdu)
}

fn packet(pdu: &[u8]) -> Packet {
    let mut packet = [0; PACKET_SIZE];
    packet[0] = (HEADER + pdu.len()) as u8;
    packet[1] = FRAME_TYPE;
    packet[HEADER..HEADER + pdu.len()].copy_from_slice(pdu);
    packet
}

fn pdu(packet: &Packet) -> Option<&[u8]> {
    let length = usize::from(packet[0]);
    (packet[1] == FRAME_TYPE && length <= PACKET_SIZE).then(|| packet.get(HEADER..length))?
}

fn words(bytes: &[u8]) -> Vec<u16> {
    bytes
        .as_chunks()
        .0
        .iter()
        .map(|pair| u16::from_be_bytes(*pair))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn padded(bytes: &[u8]) -> Packet {
        let mut packet = [0; PACKET_SIZE];
        packet[..bytes.len()].copy_from_slice(bytes);
        packet
    }

    const READ: Request = Request::Read {
        area: Area::Input,
        address: 0,
        count: 2,
    };

    #[test]
    fn read_request_as_the_x12_accepts_it() {
        let request = Request::Read {
            area: Area::Input,
            address: 0,
            count: 8,
        };
        assert_eq!(request.encode(), padded(&[0x07, 0x30, 0x04, 0, 0, 0, 8]));
    }

    #[test]
    fn longest_frames_fill_the_packet() {
        let request = Request::Write {
            address: 0x8C00,
            values: vec![1; MAX_WRITE],
        };
        assert_eq!(request.encode()[0], 64);
        assert_eq!(Request::decode(&request.encode()), Some(request));
        let read = Request::Read {
            area: Area::Holding,
            address: 0,
            count: MAX_READ,
        };
        let answer = encode_answer(&read, Ok(vec![7; 30]));
        assert_eq!(answer[0], 64);
        assert_eq!(read.answer(&answer).unwrap().unwrap(), vec![7; 30]);
    }

    #[test]
    fn exception_as_the_x12_sends_it() {
        let answer = READ.answer(&padded(&[0x04, 0x30, 0x84, 0x02])).unwrap();
        assert!(matches!(answer, Err(Error::Refused { code: 2 })));
    }

    #[test]
    fn foreign_packets_are_no_answer() {
        // Log data, another function, another number of registers, cut off.
        for bytes in [
            &[0x08, 0x10, 0x04, 0x04, 0, 1, 0, 2][..],
            &[0x08, 0x30, 0x03, 0x04, 0, 1, 0, 2],
            &[0x06, 0x30, 0x04, 0x02, 0, 1],
            &[0x05, 0x30, 0x04, 0x04, 0],
            &[0xFF, 0x30, 0x04],
            &[0x00, 0x30],
        ] {
            assert!(READ.answer(&padded(bytes)).is_none(), "{bytes:02x?}");
        }
    }

    #[test]
    fn answer_to_another_write_is_no_answer() {
        let sent = Request::Write {
            address: 0x8002,
            values: vec![0, 0x55AA, 0],
        };
        let other = Request::Write {
            address: 0x8000,
            values: vec![0; 5],
        };
        assert!(sent.answer(&encode_answer(&sent, Ok(vec![]))).unwrap().is_ok());
        assert!(sent.answer(&encode_answer(&other, Ok(vec![]))).is_none());
    }
}
