//! The radio of the chip, as Nordic made it, without Bluetooth around: packets of 255 bytes at most, a million bits a second, that every other
//! nRF52840 with this program hears (product specification, 6.20).

use alloc::vec::Vec;

use embassy_nrf::Peri;
use embassy_nrf::pac::radio::vals;
use embassy_nrf::pac::{RADIO, radio::Radio as Registers};
use embassy_nrf::peripherals;
use embassy_time::{Duration, Instant};

use crate::cable::Wire;
use crate::on_board::{Air, Computer, Stopped};

const LONGEST_PACKET_BYTES: usize = 255;
/// 2,407 MHz, between the first channels of Wi-Fi.
const CHANNEL: u8 = 7;
/// The radios with the same address hear one another. It is no secret, and it protects nothing.
const ADDRESS: u32 = 0x5EA1_ED01;
const ADDRESS_PREFIX: u8 = 0xB7;

/// After each of its messages, a device listens for that long.
pub const LISTENS: Duration = Duration::from_millis(30);

pub struct Radio {
    registers: Registers,
    /// The length, then the packet: the radio reads it and writes it by itself.
    packet: [u8; 1 + LONGEST_PACKET_BYTES],
    _nobody_else_has_it: Peri<'static, peripherals::RADIO>,
}

impl Radio {
    /// The clock of the chip must come from its crystal: `chip.rs` asks for it.
    pub fn new(radio: Peri<'static, peripherals::RADIO>) -> Self {
        let registers = RADIO;
        registers.mode().write(|mode| mode.set_mode(vals::Mode::Nrf1mbit));
        registers.frequency().write(|frequency| frequency.set_frequency(CHANNEL));
        registers.txpower().write(|power| power.set_txpower(vals::Txpower::_0dBm));
        registers.pcnf0().write(|format| {
            format.set_lflen(8); // the length is on eight bits
            format.set_plen(vals::Plen::_8bit);
        });
        registers.pcnf1().write(|format| {
            format.set_maxlen(LONGEST_PACKET_BYTES as u8);
            format.set_balen(4);
            format.set_whiteen(true); // no long rows of zeros or ones on the air
        });
        registers.datawhiteiv().write(|start| start.set_datawhiteiv(CHANNEL));
        registers.base0().write_value(ADDRESS);
        registers.prefix0().write(|prefix| prefix.set_ap0(ADDRESS_PREFIX));
        registers.rxaddresses().write(|heard| heard.set_addr0(true));
        registers.crccnf().write(|check| check.set_len(vals::Len::Three));
        registers.crcpoly().write(|check| check.set_crcpoly(0x0000_065B));
        registers.crcinit().write(|check| check.set_crcinit(0x0055_5555));
        registers.shorts().write(|then| {
            then.set_ready_start(true);
            then.set_end_disable(true);
        });
        Self { registers, packet: [0; 1 + LONGEST_PACKET_BYTES], _nobody_else_has_it: radio }
    }

    /// Comes back when the packet has left. What is longer than 255 bytes is not sent.
    pub fn send(&mut self, packet: &[u8]) {
        let Ok(length) = u8::try_from(packet.len()) else {
            return;
        };
        self.packet[0] = length;
        self.packet[1..=packet.len()].copy_from_slice(packet);
        self.start();
        self.registers.tasks_txen().write_value(1);
        while !self.is_over() {}
    }

    /// The first packet that comes in this time. A packet damaged on the way counts for nothing.
    pub fn receive(&mut self, time: Duration) -> Option<Vec<u8>> {
        let end = Instant::now() + time;
        while Instant::now() < end {
            self.start();
            self.registers.tasks_rxen().write_value(1);
            while !self.is_over() {
                if Instant::now() >= end {
                    self.registers.tasks_disable().write_value(1);
                    while !self.is_over() {}
                    return None;
                }
            }
            if self.registers.crcstatus().read().crcstatus() == vals::Crcstatus::CrcOk {
                let length = usize::from(self.packet[0]);
                return self.packet.get(1..=length).map(<[u8]>::to_vec);
            }
        }
        None
    }

    fn start(&mut self) {
        self.registers.packetptr().write_value(self.packet.as_mut_ptr() as u32);
        self.registers.events_disabled().write_value(0);
        // What the processor wrote is in the memory before the radio looks at it.
        cortex_m::asm::dsb();
    }

    /// The radio goes to sleep after each packet.
    fn is_over(&self) -> bool {
        let is_over = self.registers.events_disabled().read() != 0;
        cortex_m::asm::dmb();
        is_over
    }
}

impl Air for Radio {
    fn exchange<W: Wire>(
        &mut self,
        _: &mut Computer<W>,
        message: &[u8],
    ) -> Result<Vec<Vec<u8>>, Stopped> {
        self.send(message);
        Ok(self.listen())
    }

    fn listen(&mut self) -> Vec<Vec<u8>> {
        let end = Instant::now() + LISTENS;
        let mut heard = Vec::new();
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            heard.extend(self.receive(left));
        }
        heard
    }
}
