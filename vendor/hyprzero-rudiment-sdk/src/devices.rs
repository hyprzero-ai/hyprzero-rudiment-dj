//! Show control over the network, done by the program itself: OSC messages
//! out and in, and DMX over Art-Net or sACN. All of it is plain UDP from the
//! standard library, so a Rudiment needs no other crate and no help from
//! HyprZero for them.
//!
//! MIDI goes through HyprZero instead: see [`crate::program::App::midi_ports`].
use std::{
    io,
    net::{Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket},
};

/// One argument of an OSC message.
#[derive(Clone, Debug, PartialEq)]
pub enum OscArg {
    Int(i32),
    Float(f32),
    Text(String),
}
impl From<i32> for OscArg {
    fn from(value: i32) -> Self {
        Self::Int(value)
    }
}
impl From<f32> for OscArg {
    fn from(value: f32) -> Self {
        Self::Float(value)
    }
}
impl From<f64> for OscArg {
    fn from(value: f64) -> Self {
        Self::Float(value as f32)
    }
}
impl From<&str> for OscArg {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

/// Text as OSC writes it: its bytes, a zero, and zeros up to a multiple of
/// four.
fn osc_text(out: &mut Vec<u8>, text: &str) {
    out.extend_from_slice(text.as_bytes());
    out.push(0);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

/// The bytes of one OSC 1.0 message. The address starts with `/`.
pub fn osc_message(address: &str, arguments: &[OscArg]) -> io::Result<Vec<u8>> {
    let plain = |text: &str| text.is_ascii() && !text.contains('\0');
    if !address.starts_with('/') || !plain(address) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "An OSC address is ASCII and starts with a slash",
        ));
    }
    let mut out = Vec::new();
    osc_text(&mut out, address);
    let mut tags = String::from(",");
    for argument in arguments {
        tags.push(match argument {
            OscArg::Int(_) => 'i',
            OscArg::Float(_) => 'f',
            OscArg::Text(_) => 's',
        });
    }
    osc_text(&mut out, &tags);
    for argument in arguments {
        match argument {
            OscArg::Int(value) => out.extend_from_slice(&value.to_be_bytes()),
            OscArg::Float(value) => out.extend_from_slice(&value.to_be_bytes()),
            OscArg::Text(text) if plain(text) => osc_text(&mut out, text),
            OscArg::Text(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "An OSC text argument is ASCII",
                ));
            }
        }
    }
    Ok(out)
}

fn destination(to: &str, default_port: u16) -> io::Result<SocketAddr> {
    let found = if to.contains(':') {
        to.to_socket_addrs()?.next()
    } else {
        (to, default_port).to_socket_addrs()?.next()
    };
    found.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "No such address"))
}

fn socket(to: &SocketAddr) -> io::Result<UdpSocket> {
    let socket = UdpSocket::bind(if to.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" })?;
    // Lighting desks and nodes are often reached by a broadcast address.
    socket.set_broadcast(true)?;
    Ok(socket)
}

/// A place OSC messages go to.
pub struct Osc {
    socket: UdpSocket,
    to: SocketAddr,
}
impl Osc {
    /// `to` is `host:port`, such as `127.0.0.1:9000`.
    pub fn to(to: &str) -> io::Result<Self> {
        let to = destination(to, 9000)?;
        Ok(Self {
            socket: socket(&to)?,
            to,
        })
    }
    pub fn send(&self, address: &str, arguments: &[OscArg]) -> io::Result<()> {
        self.socket
            .send_to(&osc_message(address, arguments)?, self.to)
            .map(drop)
    }
}

/// OSC text at `at`: the text and where the next field starts.
fn osc_read_text(bytes: &[u8], at: usize) -> Option<(&str, usize)> {
    let rest = bytes.get(at..)?;
    let end = rest.iter().position(|byte| *byte == 0)?;
    let text = std::str::from_utf8(&rest[..end]).ok()?;
    Some((text, at + (end + 4) / 4 * 4))
}

/// The messages in one received OSC packet, as address and arguments: one
/// for a plain message, every message of a bundle for a bundle. Whole
/// numbers, decimals, text and true or false are read; a message with any
/// other kind of argument is left out.
pub fn osc_messages(packet: &[u8]) -> Vec<(String, Vec<OscArg>)> {
    fn read(packet: &[u8], depth: usize, out: &mut Vec<(String, Vec<OscArg>)>) {
        if packet.starts_with(b"#bundle\0") {
            // A time tag, then elements, each behind its length.
            let mut at = 16;
            while depth < 4 && at + 4 <= packet.len() {
                let length = u32::from_be_bytes([
                    packet[at],
                    packet[at + 1],
                    packet[at + 2],
                    packet[at + 3],
                ]) as usize;
                at += 4;
                let Some(element) = packet.get(at..at + length) else {
                    return;
                };
                read(element, depth + 1, out);
                at += length;
            }
            return;
        }
        let Some((address, at)) = osc_read_text(packet, 0) else {
            return;
        };
        if !address.starts_with('/') {
            return;
        }
        // A sender may leave the type tags out: a message with no arguments.
        let Some((tags, mut at)) = osc_read_text(packet, at) else {
            out.push((address.to_owned(), Vec::new()));
            return;
        };
        let Some(tags) = tags.strip_prefix(',') else {
            return;
        };
        let mut arguments = Vec::new();
        for tag in tags.chars() {
            let four = |at: usize| packet.get(at..at + 4).map(|b| [b[0], b[1], b[2], b[3]]);
            let eight = |at: usize| {
                packet
                    .get(at..at + 8)
                    .and_then(|b| <[u8; 8]>::try_from(b).ok())
            };
            match tag {
                'i' => match four(at) {
                    Some(bytes) => {
                        arguments.push(OscArg::Int(i32::from_be_bytes(bytes)));
                        at += 4;
                    }
                    None => return,
                },
                'f' => match four(at) {
                    Some(bytes) => {
                        arguments.push(OscArg::Float(f32::from_be_bytes(bytes)));
                        at += 4;
                    }
                    None => return,
                },
                'd' => match eight(at) {
                    Some(bytes) => {
                        arguments.push(OscArg::Float(f64::from_be_bytes(bytes) as f32));
                        at += 8;
                    }
                    None => return,
                },
                's' => match osc_read_text(packet, at) {
                    Some((text, next)) => {
                        arguments.push(OscArg::Text(text.to_owned()));
                        at = next;
                    }
                    None => return,
                },
                'T' => arguments.push(OscArg::Int(1)),
                'F' => arguments.push(OscArg::Int(0)),
                _ => return,
            }
        }
        out.push((address.to_owned(), arguments));
    }
    let mut out = Vec::new();
    read(packet, 0, &mut out);
    out
}

/// A port OSC messages arrive at. Nothing waits on it: call [`OscIn::poll`]
/// on a tick (see `App::tick_every`) and take what has come since.
pub struct OscIn {
    socket: UdpSocket,
}
impl OscIn {
    /// Listen on a UDP port of this computer, on every network it is on.
    pub fn listen(port: u16) -> io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))?;
        socket.set_nonblocking(true)?;
        Ok(Self { socket })
    }
    /// The port in use: the one asked for, or the one the system gave for 0.
    pub fn port(&self) -> io::Result<u16> {
        Ok(self.socket.local_addr()?.port())
    }
    /// The messages that arrived since the last call, oldest first. Never
    /// waits; at most 256 packets a call, so a flood cannot hold the program.
    pub fn poll(&self) -> Vec<(String, Vec<OscArg>)> {
        let mut out = Vec::new();
        let mut packet = [0; 4096];
        for _ in 0..256 {
            match self.socket.recv_from(&mut packet) {
                Ok((length, _)) => out.extend(osc_messages(&packet[..length])),
                Err(_) => break,
            }
        }
        out
    }
}

/// The Art-Net port.
pub const ART_NET_PORT: u16 = 6454;

/// The bytes of one ArtDmx packet: up to 512 levels for one universe.
pub fn art_dmx(universe: u16, sequence: u8, levels: &[u8]) -> Vec<u8> {
    // A frame has an even number of slots, 2 to 512.
    let slots = (levels.len().clamp(2, 512) + 1) & !1;
    let mut out = Vec::with_capacity(18 + slots);
    out.extend_from_slice(b"Art-Net\0");
    out.extend_from_slice(&[0x00, 0x50]); // OpDmx, low byte first
    out.extend_from_slice(&[0, 14]); // protocol version
    out.push(sequence);
    out.push(0); // physical port, informative
    out.push((universe & 0xff) as u8);
    out.push(((universe >> 8) & 0x7f) as u8);
    out.extend_from_slice(&(slots as u16).to_be_bytes());
    out.extend(levels.iter().copied().take(512));
    out.resize(18 + slots, 0);
    out
}

/// One DMX universe sent as Art-Net. Dropping it sends a blackout, so a
/// Rudiment that stops does not leave the lights on.
pub struct ArtNet {
    socket: UdpSocket,
    to: SocketAddr,
    universe: u16,
    sequence: u8,
    slots: usize,
}
impl ArtNet {
    /// `to` is the node's address, with the Art-Net port unless another is
    /// given: `192.168.1.50`, `2.255.255.255` or `127.0.0.1:6454`.
    pub fn to(to: &str, universe: u16) -> io::Result<Self> {
        let to = destination(to, ART_NET_PORT)?;
        Ok(Self {
            socket: socket(&to)?,
            to,
            universe,
            sequence: 0,
            slots: 0,
        })
    }
    /// Send one frame: the level of every slot from the first, 0 to 255.
    /// Nodes expect a frame again at least every few seconds.
    pub fn send(&mut self, levels: &[u8]) -> io::Result<()> {
        // Sequence 0 means "no ordering"; a running count goes 1 to 255.
        self.sequence = self.sequence % 255 + 1;
        self.slots = self.slots.max(levels.len().min(512));
        self.socket
            .send_to(&art_dmx(self.universe, self.sequence, levels), self.to)
            .map(drop)
    }
    /// Every slot sent so far to zero.
    pub fn blackout(&mut self) -> io::Result<()> {
        let dark = vec![0; self.slots.max(2)];
        self.send(&dark)
    }
}
impl Drop for ArtNet {
    fn drop(&mut self) {
        if self.slots > 0 {
            let _ = self.blackout();
        }
    }
}

/// The sACN (E1.31) port.
pub const SACN_PORT: u16 = 5568;

/// The bytes of one sACN data packet: up to 512 levels for one universe from
/// the source named `source` with the 16-byte identity `cid`. `options` is
/// 0, or 0x40 for the last packet of a stream.
pub fn sacn_data(
    cid: [u8; 16],
    source: &str,
    universe: u16,
    sequence: u8,
    options: u8,
    levels: &[u8],
) -> Vec<u8> {
    let slots = levels.len().clamp(1, 512);
    let total = 126 + slots;
    // Each layer starts with its length from that point, under the flags 0x7.
    let length = |from: usize| (0x7000 | (total - from) as u16).to_be_bytes();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&[0x00, 0x10, 0x00, 0x00]);
    out.extend_from_slice(b"ASC-E1.17\0\0\0");
    out.extend_from_slice(&length(16));
    out.extend_from_slice(&4_u32.to_be_bytes()); // data packet
    out.extend_from_slice(&cid);
    out.extend_from_slice(&length(38));
    out.extend_from_slice(&2_u32.to_be_bytes()); // DMP data
    let mut name = [0_u8; 64];
    let mut end = source.len().min(63);
    while !source.is_char_boundary(end) {
        end -= 1;
    }
    name[..end].copy_from_slice(&source.as_bytes()[..end]);
    out.extend_from_slice(&name);
    out.push(100); // priority
    out.extend_from_slice(&[0, 0]); // no synchronization
    out.push(sequence);
    out.push(options);
    out.extend_from_slice(&universe.to_be_bytes());
    out.extend_from_slice(&length(115));
    out.extend_from_slice(&[0x02, 0xa1, 0x00, 0x00, 0x00, 0x01]);
    out.extend_from_slice(&(1 + slots as u16).to_be_bytes());
    out.push(0); // start code: dimmer levels
    out.extend(levels.iter().copied().take(512));
    out.resize(total, 0);
    out
}

/// One DMX universe sent as sACN (E1.31). Dropping it sends a blackout and
/// ends the stream, so a Rudiment that stops does not leave the lights on.
pub struct Sacn {
    socket: UdpSocket,
    to: SocketAddr,
    universe: u16,
    sequence: u8,
    slots: usize,
    cid: [u8; 16],
    source: String,
}
impl Sacn {
    /// Send to everyone who listens to the universe (1 to 63999) on the
    /// local network, the usual way for sACN.
    pub fn multicast(universe: u16) -> io::Result<Self> {
        let [high, low] = universe.to_be_bytes();
        Self::open(
            SocketAddr::from((Ipv4Addr::new(239, 255, high, low), SACN_PORT)),
            universe,
        )
    }
    /// Send to one receiver: `192.168.1.50` or `127.0.0.1:5568`.
    pub fn to(to: &str, universe: u16) -> io::Result<Self> {
        Self::open(destination(to, SACN_PORT)?, universe)
    }
    fn open(to: SocketAddr, universe: u16) -> io::Result<Self> {
        if !(1..=63999).contains(&universe) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "An sACN universe is 1 to 63999",
            ));
        }
        // A source keeps one identity while it runs. The standard library's
        // hasher starts from keys the system picked at random.
        use std::hash::{BuildHasher, Hasher};
        let mut cid = [0; 16];
        for half in cid.chunks_mut(8) {
            let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
            hasher.write_u32(std::process::id());
            half.copy_from_slice(&hasher.finish().to_be_bytes());
        }
        Ok(Self {
            socket: socket(&to)?,
            to,
            universe,
            sequence: 0,
            slots: 0,
            cid,
            source: "HyprZero Rudiment".to_owned(),
        })
    }
    /// The name receivers show for this source.
    pub fn named(mut self, source: &str) -> Self {
        self.source = source.to_owned();
        self
    }
    fn packet(&mut self, options: u8, levels: &[u8]) -> io::Result<()> {
        let packet = sacn_data(
            self.cid,
            &self.source,
            self.universe,
            self.sequence,
            options,
            levels,
        );
        self.sequence = self.sequence.wrapping_add(1);
        self.socket.send_to(&packet, self.to).map(drop)
    }
    /// Send one frame: the level of every slot from the first, 0 to 255.
    /// Receivers expect a frame again at least every two seconds.
    pub fn send(&mut self, levels: &[u8]) -> io::Result<()> {
        self.slots = self.slots.max(levels.len().min(512));
        self.packet(0, levels)
    }
    /// Every slot sent so far to zero.
    pub fn blackout(&mut self) -> io::Result<()> {
        let dark = vec![0; self.slots.max(1)];
        self.send(&dark)
    }
}
impl Drop for Sacn {
    fn drop(&mut self) {
        if self.slots > 0 {
            let dark = vec![0; self.slots];
            let _ = self.packet(0, &dark);
            // The standard asks for the end of a stream three times.
            for _ in 0..3 {
                let _ = self.packet(0x40, &dark);
            }
        }
    }
}

/// Soft takeover for a hardware control that does not know where the value
/// stands: the control is ignored until it reaches the value or passes over
/// it, then it moves the value. Positions are 0 to 1.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pickup {
    caught: bool,
    last: Option<f64>,
}
impl Pickup {
    /// How close counts as reached: two steps of a 7-bit control.
    pub const NEAR: f64 = 2. / 127.;
    /// The control reports `control` while the value stands at `value`.
    /// Returns the new value once the control has it.
    pub fn take(&mut self, control: f64, value: f64) -> Option<f64> {
        let crossed = self
            .last
            .is_some_and(|last| (last - value) * (control - value) <= 0.);
        self.last = Some(control);
        if !self.caught && ((control - value).abs() <= Self::NEAR || crossed) {
            self.caught = true;
        }
        self.caught.then_some(control)
    }
    /// The value was moved from elsewhere: the control has to reach it again.
    pub fn release(&mut self) {
        self.caught = false;
    }
    pub fn caught(&self) -> bool {
        self.caught
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_osc_message_is_padded_text_tags_and_big_endian_numbers() {
        let bytes = osc_message("/fader/1", &[0.5_f32.into(), 7.into(), "go".into()]).unwrap();
        let mut expected = b"/fader/1\0\0\0\0,ifs\0\0\0\0".to_vec();
        // The tags are written in the order of the arguments.
        expected[12..16].copy_from_slice(b",fis");
        expected.extend_from_slice(&0.5_f32.to_be_bytes());
        expected.extend_from_slice(&7_i32.to_be_bytes());
        expected.extend_from_slice(b"go\0\0");
        assert_eq!(bytes, expected);
        assert_eq!(bytes.len() % 4, 0);
        assert!(osc_message("fader", &[]).is_err());
        assert_eq!(osc_message("/a", &[]).unwrap(), b"/a\0\0,\0\0\0");
    }

    #[test]
    fn an_art_dmx_packet_carries_an_even_frame_for_its_universe() {
        let packet = art_dmx(0x0102, 9, &[255, 128, 1]);
        assert_eq!(&packet[..8], b"Art-Net\0");
        assert_eq!(&packet[8..12], &[0x00, 0x50, 0, 14]);
        assert_eq!(packet[12], 9);
        // Universe 0x0102: low byte, then the net.
        assert_eq!(&packet[14..16], &[0x02, 0x01]);
        // Three levels travel as a frame of four slots.
        assert_eq!(&packet[16..18], &[0, 4]);
        assert_eq!(&packet[18..], &[255, 128, 1, 0]);
        assert_eq!(art_dmx(0, 0, &[0; 600]).len(), 18 + 512);
        assert_eq!(art_dmx(0, 0, &[]).len(), 18 + 2);
    }

    #[test]
    fn a_frame_reaches_a_local_listener_and_a_drop_blacks_it_out() {
        let listener = UdpSocket::bind("127.0.0.1:0").unwrap();
        listener
            .set_read_timeout(Some(std::time::Duration::from_secs(2)))
            .unwrap();
        let to = listener.local_addr().unwrap().to_string();
        let mut lights = ArtNet::to(&to, 3).unwrap();
        lights.send(&[10, 20, 30, 40]).unwrap();
        let mut buffer = [0_u8; 600];
        let (len, _) = listener.recv_from(&mut buffer).unwrap();
        assert_eq!(&buffer[18..len], &[10, 20, 30, 40]);
        assert_eq!(buffer[12], 1);
        drop(lights);
        let (len, _) = listener.recv_from(&mut buffer).unwrap();
        assert_eq!(&buffer[18..len], &[0, 0, 0, 0]);
        assert_eq!(buffer[12], 2);

        let osc = Osc::to(&to).unwrap();
        osc.send("/go", &[1.into()]).unwrap();
        let (len, _) = listener.recv_from(&mut buffer).unwrap();
        assert_eq!(&buffer[..len], b"/go\0,i\0\0\0\0\0\x01");
    }

    #[test]
    fn received_osc_is_read_back_message_by_message() {
        let level = osc_message("/desk/level", &[0.25.into(), 3.into(), "ab".into()]).unwrap();
        assert_eq!(
            osc_messages(&level),
            [(
                "/desk/level".to_owned(),
                vec![
                    OscArg::Float(0.25),
                    OscArg::Int(3),
                    OscArg::Text("ab".into())
                ]
            )]
        );
        // A bundle carries several messages behind a time tag.
        let go = osc_message("/go", &[]).unwrap();
        let mut bundle = b"#bundle\0".to_vec();
        bundle.extend_from_slice(&[0; 8]);
        for message in [&level, &go] {
            bundle.extend_from_slice(&(message.len() as u32).to_be_bytes());
            bundle.extend_from_slice(message);
        }
        let read = osc_messages(&bundle);
        assert_eq!(read.len(), 2);
        assert_eq!(read[1], ("/go".to_owned(), vec![]));
        // True, false and a double are read; a cut or foreign packet is not.
        let mut flags = b"/f\0\0,TFd\0\0\0\0".to_vec();
        flags.extend_from_slice(&0.5_f64.to_be_bytes());
        assert_eq!(
            osc_messages(&flags)[0].1,
            [OscArg::Int(1), OscArg::Int(0), OscArg::Float(0.5)]
        );
        assert!(osc_messages(&level[..level.len() - 2]).is_empty());
        assert!(osc_messages(b"Art-Net\0\0\x50").is_empty());
        assert!(osc_messages(&[]).is_empty());
    }

    #[test]
    fn a_listening_port_gives_what_arrived_and_never_waits() {
        let listener = OscIn::listen(0).unwrap();
        assert!(listener.poll().is_empty());
        let port = listener.port().unwrap();
        let sender = Osc::to(&format!("127.0.0.1:{port}")).unwrap();
        sender.send("/a", &[1.into()]).unwrap();
        sender.send("/b", &[0.5.into()]).unwrap();
        let mut heard = Vec::new();
        for _ in 0..200 {
            heard.extend(listener.poll());
            if heard.len() == 2 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(
            heard,
            [
                ("/a".to_owned(), vec![OscArg::Int(1)]),
                ("/b".to_owned(), vec![OscArg::Float(0.5)])
            ]
        );
    }

    #[test]
    fn an_sacn_packet_has_the_three_layers_with_their_lengths() {
        let cid = [7; 16];
        let packet = sacn_data(cid, "Desk", 0x0102, 9, 0, &[255, 128, 1]);
        assert_eq!(packet.len(), 126 + 3);
        assert_eq!(&packet[..4], &[0x00, 0x10, 0x00, 0x00]);
        assert_eq!(&packet[4..16], b"ASC-E1.17\0\0\0");
        // Root layer: 113 bytes follow its length field's start.
        assert_eq!(&packet[16..18], &(0x7000_u16 | (129 - 16)).to_be_bytes());
        assert_eq!(&packet[18..22], &[0, 0, 0, 4]);
        assert_eq!(&packet[22..38], &cid);
        assert_eq!(&packet[38..40], &(0x7000_u16 | (129 - 38)).to_be_bytes());
        assert_eq!(&packet[40..44], &[0, 0, 0, 2]);
        assert_eq!(&packet[44..48], b"Desk");
        assert_eq!(packet[48], 0);
        assert_eq!(packet[108], 100);
        assert_eq!(packet[111], 9);
        assert_eq!(packet[112], 0);
        assert_eq!(&packet[113..115], &[0x01, 0x02]);
        assert_eq!(&packet[115..117], &(0x7000_u16 | (129 - 115)).to_be_bytes());
        assert_eq!(&packet[117..123], &[0x02, 0xa1, 0, 0, 0, 1]);
        // The start code and three levels.
        assert_eq!(&packet[123..125], &[0, 4]);
        assert_eq!(&packet[125..], &[0, 255, 128, 1]);
        assert_eq!(sacn_data(cid, "", 1, 0, 0, &[0; 600]).len(), 126 + 512);
        assert!(Sacn::to("127.0.0.1", 0).is_err());
    }

    #[test]
    fn an_sacn_stream_reaches_a_listener_and_ends_dark() {
        let listener = UdpSocket::bind("127.0.0.1:0").unwrap();
        listener
            .set_read_timeout(Some(std::time::Duration::from_secs(2)))
            .unwrap();
        let to = listener.local_addr().unwrap().to_string();
        let mut lights = Sacn::to(&to, 5).unwrap().named("Test desk");
        lights.send(&[10, 20]).unwrap();
        let mut buffer = [0_u8; 700];
        let (len, _) = listener.recv_from(&mut buffer).unwrap();
        assert_eq!(&buffer[126..len], &[10, 20]);
        assert_eq!(&buffer[44..53], b"Test desk");
        assert_eq!(&buffer[113..115], &[0, 5]);
        let cid = buffer[22..38].to_vec();
        drop(lights);
        // A dark frame, then the end of the stream three times.
        let mut options = Vec::new();
        for _ in 0..4 {
            let (len, _) = listener.recv_from(&mut buffer).unwrap();
            assert_eq!(&buffer[126..len], &[0, 0]);
            assert_eq!(&buffer[22..38], &cid[..]);
            options.push(buffer[112]);
        }
        assert_eq!(options, [0, 0x40, 0x40, 0x40]);
    }

    #[test]
    fn a_control_takes_over_only_after_it_reaches_the_value() {
        let mut pickup = Pickup::default();
        // The value stands at 0.8; the fader comes up from 0.2.
        assert_eq!(pickup.take(0.2, 0.8), None);
        assert_eq!(pickup.take(0.5, 0.8), None);
        // It passes over 0.8 between two reports: caught.
        assert_eq!(pickup.take(0.85, 0.8), Some(0.85));
        assert_eq!(pickup.take(0.3, 0.85), Some(0.3));
        // Moved from elsewhere: the control waits again, and near is enough.
        pickup.release();
        assert_eq!(pickup.take(0.3, 0.6), None);
        assert_eq!(pickup.take(0.59, 0.6), Some(0.59));
    }
}
