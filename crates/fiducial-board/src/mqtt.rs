//! MQTT 3.1.1 over any byte stream: the client a runtime without a ready-made
//! one uses, written once and tested on the host.
//!
//! It speaks the part a node needs and nothing else: `CONNECT` with a will and a
//! username and password, `PUBLISH` and `SUBSCRIBE` at QoS 0, and the messages the
//! broker sends back. There is no timer in it: a `PINGREQ` is [`Client::ping`],
//! sent by whoever owns a clock, and a node that connects with a keep-alive of 0
//! relies on the transport's own keep-alive to notice a dead link.
//!
//! **Reading is not cancel-safe.** [`Mqtt::next`] reads a whole packet; drop its
//! future in the middle (a `select` against a timer) and the stream is out of step,
//! so a caller that must stop waiting closes the connection instead.

use embedded_io_async::{Read, Write};

use crate::net::{Connect, Incoming, Mqtt, NetError};

/// Who the node is to the broker.
#[derive(Debug, Clone, Copy)]
pub struct Credentials<'a> {
    /// The MQTT client id; the device id.
    pub client_id: &'a str,
    /// The MQTT user name; the device id too.
    pub username: &'a str,
    /// The password written by `fid provision`.
    pub password: &'a [u8],
}

/// An MQTT session over a stream.
pub struct Client<T> {
    io: T,
}

fn lost<E>(_: E) -> NetError {
    NetError::Lost
}

/// `remaining` as MQTT's variable-length integer, into `out`; how many bytes.
fn varint(mut n: usize, out: &mut [u8; 4]) -> usize {
    let mut i = 0;
    loop {
        let mut b = (n % 128) as u8;
        n /= 128;
        if n > 0 {
            b |= 0x80;
        }
        out[i] = b;
        i += 1;
        if n == 0 {
            return i;
        }
    }
}

impl<T: Read + Write> Client<T> {
    /// Open a session on `io`: send `CONNECT`, wait for the `CONNACK`.
    pub async fn connect(
        io: T,
        cred: Credentials<'_>,
        with: Connect<'_>,
    ) -> Result<Self, NetError> {
        let mut c = Client { io };
        let w = &with.will;
        let len = |s: &[u8]| 2 + s.len();
        let remaining = 10
            + len(cred.client_id.as_bytes())
            + len(w.topic.as_bytes())
            + len(w.payload)
            + len(cred.username.as_bytes())
            + len(cred.password);
        let mut head = [0u8; 16];
        head[0] = 0x10;
        let mut v = [0u8; 4];
        let n = varint(remaining, &mut v);
        head[1..=n].copy_from_slice(&v[..n]);
        let mut at = 1 + n;
        // Protocol name and level, then the flags: user name, password, will
        // retain, will, clean session.
        head[at..at + 7].copy_from_slice(&[0, 4, b'M', b'Q', b'T', b'T', 4]);
        at += 7;
        head[at] = 0x80 | 0x40 | (u8::from(w.retain) << 5) | 0x04 | 0x02;
        head[at + 1..at + 3].copy_from_slice(&with.keep_alive_s.to_be_bytes());
        at += 3;
        c.io.write_all(&head[..at]).await.map_err(lost)?;
        for part in [
            cred.client_id.as_bytes(),
            w.topic.as_bytes(),
            w.payload,
            cred.username.as_bytes(),
            cred.password,
        ] {
            c.put(part).await?;
        }
        c.io.flush().await.map_err(lost)?;
        let (kind, rest) = c.header().await?;
        if kind != 0x20 || rest != 2 {
            return Err(NetError::Lost);
        }
        let mut ack = [0u8; 2];
        c.io.read_exact(&mut ack).await.map_err(lost)?;
        match ack[1] {
            0 => Ok(c),
            4 | 5 => Err(NetError::Refused),
            _ => Err(NetError::Lost),
        }
    }

    /// Send a `PINGREQ`.
    pub async fn ping(&mut self) -> Result<(), NetError> {
        self.io.write_all(&[0xC0, 0]).await.map_err(lost)?;
        self.io.flush().await.map_err(lost)
    }

    /// Say goodbye and give the stream back.
    pub async fn disconnect(mut self) -> T {
        let _ = self.io.write_all(&[0xE0, 0]).await;
        let _ = self.io.flush().await;
        self.io
    }

    /// A length-prefixed field.
    async fn put(&mut self, s: &[u8]) -> Result<(), NetError> {
        let n = u16::try_from(s.len()).map_err(|_| NetError::TooLarge)?;
        self.io.write_all(&n.to_be_bytes()).await.map_err(lost)?;
        self.io.write_all(s).await.map_err(lost)
    }

    /// A packet's first byte and its remaining length.
    async fn header(&mut self) -> Result<(u8, usize), NetError> {
        let mut b = [0u8; 1];
        self.io.read_exact(&mut b).await.map_err(lost)?;
        let kind = b[0];
        let (mut n, mut mul) = (0usize, 1usize);
        for _ in 0..4 {
            self.io.read_exact(&mut b).await.map_err(lost)?;
            n += usize::from(b[0] & 0x7F) * mul;
            if b[0] & 0x80 == 0 {
                return Ok((kind, n));
            }
            mul *= 128;
        }
        Err(NetError::Lost)
    }

    async fn skip(&mut self, mut n: usize) -> Result<(), NetError> {
        let mut sink = [0u8; 32];
        while n > 0 {
            let k = n.min(sink.len());
            self.io.read_exact(&mut sink[..k]).await.map_err(lost)?;
            n -= k;
        }
        Ok(())
    }
}

impl<T: Read + Write> Mqtt for Client<T> {
    async fn publish(&mut self, topic: &str, payload: &[u8], retain: bool) -> Result<(), NetError> {
        let remaining = 2 + topic.len() + payload.len();
        let mut v = [0u8; 4];
        let n = varint(remaining, &mut v);
        let mut head = [0u8; 5];
        head[0] = 0x30 | u8::from(retain);
        head[1..=n].copy_from_slice(&v[..n]);
        self.io.write_all(&head[..=n]).await.map_err(lost)?;
        self.put(topic.as_bytes()).await?;
        self.io.write_all(payload).await.map_err(lost)?;
        self.io.flush().await.map_err(lost)
    }

    async fn subscribe(&mut self, filter: &str) -> Result<(), NetError> {
        let remaining = 2 + 2 + filter.len() + 1;
        let mut v = [0u8; 4];
        let n = varint(remaining, &mut v);
        let mut head = [0u8; 7];
        head[0] = 0x82;
        head[1..=n].copy_from_slice(&v[..n]);
        // Packet id 1: one subscription is in flight at a time.
        head[n + 1..n + 3].copy_from_slice(&1u16.to_be_bytes());
        self.io.write_all(&head[..n + 3]).await.map_err(lost)?;
        self.put(filter.as_bytes()).await?;
        self.io.write_all(&[0]).await.map_err(lost)?;
        self.io.flush().await.map_err(lost)
    }

    async fn next(&mut self, topic: &mut [u8], payload: &mut [u8]) -> Result<Incoming, NetError> {
        loop {
            let (kind, rest) = self.header().await?;
            match kind >> 4 {
                // PUBLISH
                3 => {
                    let qos = (kind >> 1) & 3;
                    let mut l = [0u8; 2];
                    self.io.read_exact(&mut l).await.map_err(lost)?;
                    let tl = usize::from(u16::from_be_bytes(l));
                    let ids = if qos > 0 { 2 } else { 0 };
                    let body = rest.checked_sub(2 + tl + ids).ok_or(NetError::Lost)?;
                    if tl > topic.len() || body > payload.len() {
                        self.skip(rest - 2).await?;
                        return Err(NetError::TooLarge);
                    }
                    self.io.read_exact(&mut topic[..tl]).await.map_err(lost)?;
                    if qos > 0 {
                        let mut id = [0u8; 2];
                        self.io.read_exact(&mut id).await.map_err(lost)?;
                        if qos == 1 {
                            self.io
                                .write_all(&[0x40, 2, id[0], id[1]])
                                .await
                                .map_err(lost)?;
                            self.io.flush().await.map_err(lost)?;
                        }
                    }
                    self.io
                        .read_exact(&mut payload[..body])
                        .await
                        .map_err(lost)?;
                    return Ok(Incoming {
                        topic_len: tl,
                        payload_len: body,
                    });
                }
                // SUBACK: a failure code is a refused subscription.
                9 => {
                    let mut b = [0u8; 1];
                    let mut refused = false;
                    for i in 0..rest {
                        self.io.read_exact(&mut b).await.map_err(lost)?;
                        refused |= i >= 2 && b[0] == 0x80;
                    }
                    if refused {
                        return Err(NetError::Refused);
                    }
                }
                // PINGRESP and anything else a broker may send: nothing to do.
                _ => self.skip(rest).await?,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::net::Will;
    use embedded_io_async::{ErrorType, Read, Write};
    use std::vec::Vec;

    /// A stream with a script to read and a record of what was written.
    struct Pipe {
        input: Vec<u8>,
        at: usize,
        out: Vec<u8>,
    }

    impl ErrorType for Pipe {
        type Error = embedded_io_async::ErrorKind;
    }
    impl Read for Pipe {
        async fn read(&mut self, buf: &mut [u8]) -> Result<usize, Self::Error> {
            let n = buf.len().min(self.input.len() - self.at).min(3);
            buf[..n].copy_from_slice(&self.input[self.at..self.at + n]);
            self.at += n;
            Ok(n)
        }
    }
    impl Write for Pipe {
        async fn write(&mut self, buf: &[u8]) -> Result<usize, Self::Error> {
            self.out.extend_from_slice(buf);
            Ok(buf.len())
        }
        async fn flush(&mut self) -> Result<(), Self::Error> {
            Ok(())
        }
    }

    fn pipe(input: &[u8]) -> Pipe {
        Pipe {
            input: input.to_vec(),
            at: 0,
            out: Vec::new(),
        }
    }

    fn cred() -> Credentials<'static> {
        Credentials {
            client_id: "node-1",
            username: "node-1",
            password: b"pw",
        }
    }

    fn with() -> Connect<'static> {
        Connect {
            will: Will {
                topic: "p/node-1/status",
                payload: b"gone",
                retain: true,
            },
            keep_alive_s: 0,
        }
    }

    fn run<F: core::future::Future>(f: F) -> F::Output {
        embassy_futures::block_on(f)
    }

    #[test]
    fn connect_sends_the_credential_and_the_will_and_reads_the_ack() {
        let mut p = pipe(&[0x20, 2, 0, 0]);
        run(Client::connect(&mut p, cred(), with())).unwrap();
        let o = &p.out;
        assert_eq!(o[0], 0x10);
        assert_eq!(usize::from(o[1]), o.len() - 2);
        assert_eq!(&o[2..9], &[0, 4, b'M', b'Q', b'T', b'T', 4]);
        // user name, password, will retain, will, clean session.
        assert_eq!(o[9], 0xE6);
        assert_eq!(&o[10..12], &[0, 0]);
        let text = std::string::String::from_utf8_lossy(&o[12..]).into_owned();
        assert!(text.contains("node-1") && text.contains("p/node-1/status"));
        assert!(text.contains("gone") && text.ends_with("pw"));
    }

    #[test]
    fn a_refused_credential_is_refused() {
        for rc in [4u8, 5] {
            let mut p = pipe(&[0x20, 2, 0, rc]);
            assert_eq!(
                run(Client::connect(&mut p, cred(), with())).err(),
                Some(NetError::Refused)
            );
        }
        let mut p = pipe(&[0x20, 2, 0, 3]);
        assert_eq!(
            run(Client::connect(&mut p, cred(), with())).err(),
            Some(NetError::Lost)
        );
        let mut p = pipe(&[]);
        assert_eq!(
            run(Client::connect(&mut p, cred(), with())).err(),
            Some(NetError::Lost)
        );
    }

    #[test]
    fn publish_and_subscribe_are_the_bytes_a_broker_expects() {
        let mut p = pipe(&[0x20, 2, 0, 0]);
        let mut c = run(Client::connect(&mut p, cred(), with())).unwrap();
        c.io.out.clear();
        run(c.publish("a/b", b"hi", true)).unwrap();
        assert_eq!(c.io.out, [0x31, 7, 0, 3, b'a', b'/', b'b', b'h', b'i']);
        c.io.out.clear();
        run(c.subscribe("a/#")).unwrap();
        assert_eq!(c.io.out, [0x82, 8, 0, 1, 0, 3, b'a', b'/', b'#', 0]);
        // A payload over 127 bytes needs a two-byte length.
        c.io.out.clear();
        run(c.publish("t", &[7u8; 200], false)).unwrap();
        assert_eq!(&c.io.out[..4], &[0x30, 0xCB, 0x01, 0]);
        assert_eq!(c.io.out.len(), 1 + 2 + 3 + 200);
    }

    #[test]
    fn next_returns_publishes_and_skips_the_rest() {
        let mut input = std::vec![0x20, 2, 0, 0];
        input.extend([0xD0, 0]); // PINGRESP
        input.extend([0x90, 3, 0, 1, 0]); // SUBACK, granted
        input.extend([0x30, 8, 0, 3, b'a', b'/', b'b', b'h', b'i', b'!']); // a/b = "hi!"
        let mut p = pipe(&input);
        let mut c = run(Client::connect(&mut p, cred(), with())).unwrap();
        let (mut t, mut d) = ([0u8; 16], [0u8; 16]);
        let m = run(c.next(&mut t, &mut d)).unwrap();
        assert_eq!(&t[..m.topic_len], b"a/b");
        assert_eq!(&d[..m.payload_len], b"hi!");
    }

    #[test]
    fn a_message_too_big_is_reported_and_the_stream_stays_in_step() {
        let mut input = std::vec![0x20, 2, 0, 0];
        input.extend([0x30, 12, 0, 1, b't']);
        input.extend([9u8; 9]);
        input.extend([0x30, 5, 0, 1, b't', b'o', b'k']);
        let mut p = pipe(&input);
        let mut c = run(Client::connect(&mut p, cred(), with())).unwrap();
        let (mut t, mut d) = ([0u8; 4], [0u8; 4]);
        assert_eq!(run(c.next(&mut t, &mut d)).err(), Some(NetError::TooLarge));
        let m = run(c.next(&mut t, &mut d)).unwrap();
        assert_eq!(&d[..m.payload_len], b"ok");
    }

    #[test]
    fn a_failed_subscription_and_a_qos1_message_are_handled() {
        let mut input = std::vec![0x20, 2, 0, 0, 0x90, 3, 0, 1, 0x80];
        input.extend([0x32, 7, 0, 1, b't', 0, 9, b'o', b'k']);
        let mut p = pipe(&input);
        let mut c = run(Client::connect(&mut p, cred(), with())).unwrap();
        let (mut t, mut d) = ([0u8; 4], [0u8; 4]);
        assert_eq!(run(c.next(&mut t, &mut d)).err(), Some(NetError::Refused));
        c.io.out.clear();
        let m = run(c.next(&mut t, &mut d)).unwrap();
        assert_eq!(&d[..m.payload_len], b"ok");
        // A QoS 1 publish is acknowledged with its packet id.
        assert_eq!(c.io.out, [0x40, 2, 0, 9]);
    }

    #[test]
    fn the_remaining_length_round_trips() {
        for n in [0usize, 127, 128, 16_383, 16_384, 2_097_151] {
            let mut v = [0u8; 4];
            let k = varint(n, &mut v);
            let mut back = 0;
            let mut mul = 1;
            for b in &v[..k] {
                back += usize::from(b & 0x7F) * mul;
                mul *= 128;
            }
            assert_eq!(back, n);
        }
    }
}
