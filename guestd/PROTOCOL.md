# guestd wire protocol

One byte stream (the VM's virtio console, `/dev/hvc0`, raw mode), carrying frames:

| offset | size | field                                   |
|-------:|-----:|-----------------------------------------|
| 0      | 1    | magic `0xA5`                            |
| 1      | 1    | type                                    |
| 2      | 4    | channel id, little endian (host-chosen) |
| 6      | 4    | payload length, little endian           |
| 10     | n    | payload                                 |

Payloads are at most 64 KiB. A reader that sees a bad magic skips bytes until the next `0xA5`.

## Host → guest

| type | name     | payload                                                                 |
|-----:|----------|-------------------------------------------------------------------------|
| 0x01 | OPEN_PTY | JSON `{"cols":80,"rows":24,"cwd":"/root","argv":["bash","-l"]?,"env":{}?}` |
| 0x02 | DATA     | bytes for the channel's stdin / PTY                                      |
| 0x03 | RESIZE   | `u16 cols, u16 rows` (LE) → `TIOCSWINSZ`, the shell gets `SIGWINCH`       |
| 0x04 | CLOSE    | empty: hang up / kill the channel's process group                        |
| 0x05 | EXEC     | JSON `{"command":"...","cwd":"/root"?}`: `bash -c`, stdin `/dev/null`, stdout+stderr merged |
| 0x06 | SIGNAL   | `u8` signal number, sent to the channel's process group                 |
| 0x07 | PING     | anything, echoed in PONG                                                 |

## Guest → host

| type | name  | payload                                       |
|-----:|-------|-----------------------------------------------|
| 0x80 | HELLO | JSON `{"version":"0.1.0"}` on channel 0, at start |
| 0x81 | DATA  | output bytes of the channel                    |
| 0x82 | EXIT  | `i32` exit code (LE); 128+n if killed by signal n |
| 0x83 | ERROR | UTF-8 message (the channel failed to start)   |
| 0x84 | PONG  | the PING payload                              |
