// Browser integration tests use only this synthetic loopback device.
import { reservationFixture } from './reservation-fixtures.mjs';
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';
import { channels, versionTable, guideData, syntheticMac, verifyGuideRequest } from './program-fixtures.mjs';

const fixture = name => readFileSync(new URL(`../fixtures/status/${name}.json`,import.meta.url),'utf8');
const programs = name => JSON.parse(readFileSync(new URL(`../fixtures/programs/${name}.json`,import.meta.url),'utf8'));
const reservations = reservationFixture();
const replies = new Map([
  ['/status/boxNameGet',fixture('box-name')], ['/status/boxStatusListGet',fixture('box-status')],
  ['/status/HDDListGet',fixture('hdd-list')], ['/status/HDDInfoGet?id=7',fixture('hdd-info').replace('1000000000000','18446744073709551615')],
  ['/status/HDDInfoGet?id=0','{"errorcode":0,"HDD":{"id":0,"usedVolumeSize":0}}'],
  ['/status/networkIfInfoGet',JSON.stringify({errorcode:0,macAddr:syntheticMac})],
]);
createServer(async (request,response) => {
  const url = new URL(request.url,'http://127.0.0.1');
  if (await reservations.handle(request,response,url)) return;
  let body, type = 'application/json';
  if (request.method === 'GET') {
    body = replies.get(request.url);
    if (url.pathname === '/status/channelListGet') body = JSON.stringify({errorcode:0,number:2,channel:channels(Number(url.searchParams.get('broadcastingType')))});
    if (url.pathname === '/status/EPGVersionInfoGet') { body=versionTable(Number(url.searchParams.get('broadcastingType'))); type='application/binary'; }
    if (url.pathname === '/recorded/titleListGet' || url.pathname === '/schedule/reservedListGet') {
      const data = programs(url.pathname.startsWith('/recorded') ? 'recordings' : 'reservations');
      const offset = Number(url.searchParams.get('startingIndex')), count=Number(url.searchParams.get('requestedCount'));
      const all = url.pathname.startsWith('/recorded') ? data.item : reservations.items();
      const item = all.slice(offset,offset+count);
      body = JSON.stringify({errorcode:0,totalMatches:all.length,numberReturned:item.length,item});
    }
  } else if (request.method === 'POST' && url.pathname === '/chEpg/EPGGet') {
    const chunks=[]; for await (const chunk of request) chunks.push(chunk);
    const data=Buffer.concat(chunks);
    if (verifyGuideRequest(data,request.headers['x-dtvtoken'])) { body=guideData(data.readUInt16BE(8)-100); type='application/binary'; }
  }
  response.writeHead(body === undefined ? 404 : 200,{'content-type':type});
  response.end(body ?? '{"errorcode":1}');
}).listen(64211,'127.0.0.1');
