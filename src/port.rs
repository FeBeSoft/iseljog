//! Accès au port : port série réel (crate `serialport`) ou émulateur IMC4.

use std::io::{self, ErrorKind, Read, Write};
use std::time::Duration;

/// État des lignes d'entrée du port.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct InputLines {
    pub cts: bool,
    pub dsr: bool,
    pub dcd: bool,
    pub ri: bool,
}

impl InputLines {
    pub fn describe(self) -> String {
        format!("CTS={} DSR={} DCD={} RI={}", u8::from(self.cts), u8::from(self.dsr), u8::from(self.dcd), u8::from(self.ri))
    }
}

/// Ce dont la liaison a besoin d'un port.
pub trait Port: Send {
    fn describe(&self) -> String;
    fn write_all(&mut self, data: &[u8]) -> io::Result<()>;
    /// Lecture avec un délai court : `Ok(0)` si rien n'est arrivé.
    fn read_some(&mut self, buf: &mut [u8]) -> io::Result<usize>;
    /// Lignes d'entrée, si le port sait les lire.
    fn input_lines(&mut self) -> Option<InputLines>;
}

/// Réglages d'ouverture.
#[derive(Clone, Debug)]
pub struct SerialSettings {
    pub name: String,
    pub baud: u32,
    pub rts: bool,
    pub dtr: bool,
}

/// Délai de lecture : court, pour surveiller le port sans bloquer la liaison.
const READ_TIMEOUT: Duration = Duration::from_millis(5);

/// Délai d'écriture d'une trame : 10 bits par octet au débit du port, plus une marge de 100 ms.
/// Le délai court de lecture ne doit jamais couper une écriture (une trame `@0A` de 30 octets
/// met 16 ms à partir à 19 200 bauds).
pub fn write_timeout(len: usize, baud: u32) -> Duration {
    let bits = len as u64 * 10;
    Duration::from_millis(bits * 1000 / u64::from(baud.max(1)) + 1 + 100)
}

pub struct SerialPortIo {
    name: String,
    baud: u32,
    port: Box<dyn serialport::SerialPort>,
}

impl SerialPortIo {
    /// 8 bits, sans parité, 1 bit de stop, sans contrôle de flux (section 2 de la spécification).
    pub fn open(s: &SerialSettings) -> Result<Self, String> {
        let mut port = serialport::new(&s.name, s.baud)
            .data_bits(serialport::DataBits::Eight)
            .parity(serialport::Parity::None)
            .stop_bits(serialport::StopBits::One)
            .flow_control(serialport::FlowControl::None)
            .timeout(READ_TIMEOUT)
            .open()
            .map_err(|e| format!("{} : {e}", s.name))?;
        port.write_request_to_send(s.rts).map_err(|e| format!("RTS : {e}"))?;
        port.write_data_terminal_ready(s.dtr).map_err(|e| format!("DTR : {e}"))?;
        // vider ce qui traînait dans le tampon du pilote
        let _ = port.clear(serialport::ClearBuffer::All);
        Ok(Self { baud: s.baud, name: format!("{} à {} bauds, 8N1, RTS={} DTR={}", s.name, s.baud, u8::from(s.rts), u8::from(s.dtr)), port })
    }
}

impl Port for SerialPortIo {
    fn describe(&self) -> String {
        self.name.clone()
    }

    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        self.port.set_timeout(write_timeout(data.len(), self.baud)).map_err(io::Error::other)?;
        let result = self.port.write_all(data).and_then(|()| self.port.flush());
        // le délai court revient dans tous les cas, sinon les lectures bloqueraient
        let restore = self.port.set_timeout(READ_TIMEOUT).map_err(io::Error::other);
        result.and(restore)
    }

    fn read_some(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.port.read(buf) {
            Ok(n) => Ok(n),
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted) => Ok(0),
            Err(e) => Err(e),
        }
    }

    fn input_lines(&mut self) -> Option<InputLines> {
        Some(InputLines {
            cts: self.port.read_clear_to_send().ok()?,
            dsr: self.port.read_data_set_ready().ok()?,
            dcd: self.port.read_carrier_detect().ok()?,
            ri: self.port.read_ring_indicator().ok()?,
        })
    }
}

/// Port disponible, avec sa description (fabricant, produit, VID:PID).
#[derive(Clone, Debug)]
pub struct PortInfo {
    pub name: String,
    pub description: String,
}

pub fn list_ports() -> Vec<PortInfo> {
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };
    ports
        .into_iter()
        .map(|p| {
            let description = match p.port_type {
                serialport::SerialPortType::UsbPort(u) => {
                    let mut parts: Vec<String> = [u.manufacturer, u.product].into_iter().flatten().collect();
                    parts.push(format!("{:04X}:{:04X}", u.vid, u.pid));
                    parts.join(" - ")
                }
                serialport::SerialPortType::BluetoothPort => "Bluetooth".to_owned(),
                serialport::SerialPortType::PciPort => "PCI".to_owned(),
                serialport::SerialPortType::Unknown => String::new(),
            };
            PortInfo { name: p.port_name, description }
        })
        .collect()
}
