import zlib from 'node:zlib'

/** Archives built byte by byte: there is no RAR writer to depend on, and files stay readable in the test. */

export type FixtureFile = {name: string; data: Buffer; encrypted?: boolean}

const crc32 = (data: Buffer) => {
  let crc = ~0
  for (const byte of data) {
    crc ^= byte
    for (let bit = 0; bit < 8; bit += 1) crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0)
  }
  return ~crc >>> 0
}

const u16 = (value: number) => Buffer.from([value & 255, (value >> 8) & 255])
const u32 = (value: number) => {
  const buffer = Buffer.alloc(4)
  buffer.writeUInt32LE(value >>> 0)
  return buffer
}

/** A solid-colour 40x60 PNG: a real image, so covers can be made from it. */
export function png(red: number, green: number, blue: number): Buffer {
  const chunk = (type: string, data: Buffer) => {
    const body = Buffer.concat([Buffer.from(type), data])
    const size = Buffer.alloc(4)
    size.writeUInt32BE(data.length)
    const crc = Buffer.alloc(4)
    crc.writeUInt32BE(crc32(body))
    return Buffer.concat([size, body, crc])
  }
  const header = Buffer.alloc(13)
  header.writeUInt32BE(40, 0)
  header.writeUInt32BE(60, 4)
  header.set([8, 2, 0, 0, 0], 8)
  const row = Buffer.concat([Buffer.from([0]), ...Array.from({length: 40}, () => Buffer.from([red, green, blue]))])
  return Buffer.concat([
    Buffer.from('\x89PNG\r\n\x1a\n', 'latin1'),
    chunk('IHDR', header),
    chunk('IDAT', zlib.deflateSync(Buffer.concat(Array.from({length: 60}, () => row)))),
    chunk('IEND', Buffer.alloc(0)),
  ])
}

export function zipArchive(files: FixtureFile[]): Buffer {
  const parts: Buffer[] = []
  const central: Buffer[] = []
  let offset = 0
  for (const {name, data, encrypted} of files) {
    const encoded = Buffer.from(name)
    const common = Buffer.concat([
      u16(20), u16(encrypted ? 1 : 0), u16(0), u16(0), u16(0x21), u32(crc32(data)), u32(data.length), u32(data.length),
      u16(encoded.length), u16(0),
    ])
    const local = Buffer.concat([u32(0x04034b50), common, encoded, data])
    central.push(Buffer.concat([
      u32(0x02014b50), u16(20), common, u16(0), u16(0), u16(0), u32(0), u32(offset), encoded,
    ]))
    parts.push(local)
    offset += local.length
  }
  const directory = Buffer.concat(central)
  return Buffer.concat([
    ...parts, directory,
    u32(0x06054b50), u16(0), u16(0), u16(files.length), u16(files.length), u32(directory.length), u32(offset), u16(0),
  ])
}

export function tarArchive(files: FixtureFile[]): Buffer {
  const entry = (name: string, type: string, data: Buffer) => {
    const header = Buffer.alloc(512)
    header.write(name.slice(0, 100), 0, 'latin1')
    header.write('0000644\0', 100)
    header.write(data.length.toString(8).padStart(11, '0') + '\0', 124)
    header.write('00000000000\0', 136)
    header.write('        ', 148)
    header.write(type, 156)
    header.write('ustar\0' + '00', 257, 'latin1')
    const sum = header.reduce((total, byte) => total + byte, 0)
    header.write(sum.toString(8).padStart(6, '0') + '\0 ', 148)
    return Buffer.concat([header, data, Buffer.alloc((512 - data.length % 512) % 512)])
  }
  return Buffer.concat([
    ...files.flatMap(({name, data}) => {
      const raw = Buffer.from(name).toString('latin1')
      return raw.length > 100
        ? [entry('././@LongLink', 'L', Buffer.from(raw + '\0', 'latin1')), entry(raw, '0', data)]
        : [entry(raw, '0', data)]
    }),
    Buffer.alloc(1024),
  ])
}

/** RAR 4 with stored (method 0x30) entries. */
export function rar4Archive(files: FixtureFile[]): Buffer {
  const header = (body: Buffer) => Buffer.concat([u16(crc32(body) & 0xffff), body])
  return Buffer.concat([
    Buffer.from('Rar!\x1a\x07\x00', 'latin1'),
    header(Buffer.concat([Buffer.from([0x73]), u16(0), u16(13), Buffer.alloc(6)])),
    ...files.flatMap(({name, data, encrypted}) => {
      const encoded = Buffer.from(name, 'latin1')
      return [
        header(Buffer.concat([
          Buffer.from([0x74]), u16(0x8000 | (encrypted ? 4 : 0)), u16(32 + encoded.length),
          u32(data.length), u32(data.length), Buffer.from([3]), u32(crc32(data)), u32(0x21 << 16),
          Buffer.from([20, 0x30]), u16(encoded.length), u32(0o100644), encoded,
        ])),
        data,
      ]
    }),
    header(Buffer.concat([Buffer.from([0x7b]), u16(0x4000), u16(7)])),
  ])
}

/** RAR 5 with stored entries. */
export function rar5Archive(files: FixtureFile[]): Buffer {
  const vint = (input: number) => {
    const bytes: number[] = []
    let value = input
    do {
      bytes.push((value & 0x7f) | (value > 0x7f ? 0x80 : 0))
      value >>>= 7
    } while (value)
    return Buffer.from(bytes)
  }
  const header = (body: Buffer) => {
    const sized = Buffer.concat([vint(body.length), body])
    return Buffer.concat([u32(crc32(sized)), sized])
  }
  return Buffer.concat([
    Buffer.from('Rar!\x1a\x07\x01\x00', 'latin1'),
    header(Buffer.concat([vint(1), vint(0), vint(0)])),
    ...files.flatMap(({name, data}) => {
      const encoded = Buffer.from(name)
      return [
        header(Buffer.concat([
          vint(2), vint(2), vint(data.length), vint(4), vint(data.length), vint(0o100644), u32(crc32(data)),
          vint(0), vint(1), vint(encoded.length), encoded,
        ])),
        data,
      ]
    }),
    header(Buffer.concat([vint(5), vint(0), vint(0)])),
  ])
}

/** LZMA archive made by bsdtar: 10.png (blue), 2.png (green), 1.png (red), ComicInfo.xml (series "Seven", #7). */
export const sevenZipArchive = Buffer.from(
  'N3q8ryccAANjX6DdWgEAAAAAAAAjAAAAAAAAAO1No64ARJQFxHon9vfuiY5QkIizqtVQIVnENnF76tbyCQu5g6ScBHyPqkfVVU1ran6s7AjmYXyJkeG8rAuLPB76ZiMqb4FBL++8wzpbjAnzVdYFZDBW76QdDt9EwKJ5K5kHamZC5rhfu59wn/yVQI7Hlgkzdbf2NK4G2+yktwLb7Wrnh656Etx+WUw31IOGsME5hx1EbLHZAvChSES6o2QGH3WArlRdNWcThEvCglHF0ICkTsE4QZhT/mxfAAAAgTMHrg/VMOrLVyTT/rN+L4mSvr482phlZv/mnICdeW7IFNLg4RnyLztswE3l0T+Mcz/ii/ltaYwrJoZGo8bhTdBc++5WGt80ll8IXJ0TwT40Cpprbrk1PgV/q/CaLOl5DucDKfGyruGTh5LmckYlgj165S8leb9PBfbQVAkf4b9vhMYt38bfw/ANX55QqmSxCxI6ON4WfqN2cP/SRZAAFwaAuQEJgKEABwsBAAEjAwEBBV0AAIAADIEACgE+6fPIAAA=',
  'base64',
)
