// Synthetic EIT data generated independently of the SDK parser.
import { deflateSync } from 'node:zlib';
import { createHash } from 'node:crypto';

export const syntheticMac = '02:00:00:12:34:56';
export function channels(band) {
  return [0,1].map(index => ({networkId:100+band,transportStreamId:10+band,serviceId:101+index,serviceType:1,channelNumber:11+index*10,serviceName:`Synthetic ${index ? 'Two' : 'One'}`}));
}
export function versionTable(band) {
  const rows = channels(band).map(ch => {
    const row = Buffer.alloc(band === 4 ? 80 : 144);
    row.writeUInt16BE(ch.networkId,0); row.writeUInt16BE(ch.transportStreamId,2); row.writeUInt16BE(ch.serviceId,4);
    row.writeUInt16BE(band === 4 ? 0xa000 : 0xc000,6);
    return row;
  });
  const header = Buffer.alloc(12); header.writeUInt16BE(rows.length,8);
  return Buffer.concat([header,...rows]);
}
function crc32(bytes) {
  let crc = 0xffffffff;
  for (const byte of bytes) {
    crc ^= byte << 24;
    for (let bit=0;bit<8;bit++) crc = crc & 0x80000000 ? (crc << 1) ^ 0x04c11db7 : crc << 1;
  }
  return crc >>> 0;
}
const bcd = value => (Math.floor(value/10)<<4) | value%10;
function event(day,hour,index) {
  const title = Buffer.from(`\x0eGuide program ${String(hour).padStart(2,'0')} ${index+1}`,'ascii');
  // One late program per day on the second channel has Japanese text (JIS X 0208 "ニュース").
  const description = Buffer.from(hour===21 && index===1 ? '\x1b$B%K%e!<%9' : '\x0eSynthetic guide description.','ascii');
  const data = Buffer.concat([Buffer.from('jpn'),Buffer.from([title.length]),title,Buffer.from([description.length]),description]);
  const descriptors = Buffer.concat([Buffer.from([0x4d,data.length]),data,Buffer.from([0x54,2,0x80,0])]);
  const header = Buffer.alloc(12);
  // Start at 1: event ID 0 is not reservable, and day%100 is 0 on some dates.
  header.writeUInt16BE(1+hour+day%100*24+index*4096,0);
  header.writeUInt16BE(day,2); header[4]=bcd(hour); header[7]=1;
  header.writeUInt16BE(descriptors.length,10);
  return Buffer.concat([header,descriptors]);
}
export function guideData(band) {
  const today = Math.floor((Date.now()/1000+9*3600)/86400)+40587;
  const sections = [];
  for (const [index,ch] of channels(band).entries()) {
    for (let day=today;day<today+8;day++) {
      const data = Buffer.concat(Array.from({length:24},(_,hour) => event(day,hour,index)));
      const section = Buffer.alloc(14+data.length+4);
      section[0]=0x50; section.writeUInt16BE(0xb000|(section.length-3),1);
      section.writeUInt16BE(ch.serviceId,3); section[5]=0xc1;
      section.writeUInt16BE(ch.transportStreamId,8); section.writeUInt16BE(ch.networkId,10);
      section[13]=0x50; data.copy(section,14);
      section.writeUInt32BE(crc32(section.subarray(0,-4)),section.length-4);
      sections.push(section);
    }
  }
  return Buffer.from(deflateSync(Buffer.concat(sections)).map(byte => byte^0x9d));
}
export function verifyGuideRequest(body,token) {
  const expected = createHash('sha1').update('123456/chEpg/EPGGet').update(body.subarray(0,256)).digest('base64');
  return token === expected && body.length >= 8 && body.length === 8+body.readUInt16BE(4)*24;
}
