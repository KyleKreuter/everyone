# Mapping file format

A mapping file stores a computed assignment, so that `everyone render` can animate it
again with other options without loading the images or computing the assignment again.
`everyone assign --save-mapping` and `everyone morph --save-mapping` write it. The
conventional file extension is `.evm`.

## Layout

All integers are unsigned and little-endian. `W` is the width and `H` the height. Both
describe the cell grid: with `--cells`, one entry stands for one cell, which the
renderer draws as a block at the output size; without it, cells are pixels.

| Offset | Size in bytes | Content |
|---|---|---|
| 0 | 8 | Magic value: the ASCII bytes `EVRYMAP` followed by a zero byte |
| 8 | 4 | Format version, `u32`. This document describes version `1`. |
| 12 | 4 | Width `W`, `u32` |
| 16 | 4 | Height `H`, `u32` |
| 20 | `3 · W · H` | Source colours: one RGB triple of `u8` per source pixel, row by row from the top-left |
| `20 + 3 · W · H` | `4 · W · H` | Assignment: one `u32` per output position, row by row from the top-left |

The file has exactly `20 + 7 · W · H` bytes. A 1920×1080 mapping has 14,515,220 bytes.

Source pixel `i` is the pixel at column `i mod W` and row `i div W` of the prepared
source image. The assignment entry at output position `t` is the index of the source
pixel that moves to column `t mod W` and row `t div W`.

## Validity

A reader rejects a file when:

- the first 8 bytes are not the magic value,
- the version is 0 or higher than the versions it supports,
- `W` or `H` is smaller than 2, or `W · H` is larger than 3840 · 2160,
- the file is shorter or longer than `20 + 7 · W · H` bytes, or
- the assignment does not contain every index from 0 to `W · H − 1` exactly once.

## Compatibility

A new layout gets a new version number. Readers keep reading all earlier versions.
