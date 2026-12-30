// Synthetic SOAP state for write tests. This module never contacts a device.
import { readFileSync } from 'node:fs';
const soap = 'urn:schemas-xsrs-org:service:X_ScheduledRecording:2';
const xsrs = 'urn:schemas-xsrs-org:metadata-1-0/x_srs/';
const escape = text => String(text).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;');
const unescape = text => text.replaceAll('&lt;','<').replaceAll('&gt;','>').replaceAll('&quot;','"').replaceAll('&apos;',"'").replaceAll('&amp;','&');
const get = (text, tag) => unescape(text.match(new RegExp(`<${tag}(?:\\s[^>]*)?>([\\s\\S]*?)</${tag}>`))?.[1] ?? '');
export function reservationFixture() {
  let items, update, writes, flags;
  const reset = (options = {}) => { items=JSON.parse(readFileSync(new URL('../fixtures/programs/reservations.json',import.meta.url))).item; update=0; writes=0; flags=options; for (const item of items) Object.assign(item, options.patch?.[item.id]); };
  reset();
  const wrap = items => `<xsrs xmlns="${xsrs}">${items}</xsrs>`;
  const itemXml = item => {
    let xml = `<item id="${item.id}"><scheduledStartDateTime>${item.startDateTime}</scheduledStartDateTime><scheduledDuration>${item.duration}</scheduledDuration><scheduledConditionID>${item.conditionId ?? (flags.recurring ? 'w1' : '1')}</scheduledConditionID><scheduledChannelID broadcastingType="${item.broadcastingType}" channelType="2">0x${item.serviceId.toString(16)}</scheduledChannelID><desiredMatchingID type="SI_PROGRAMID">0x${(100+item.broadcastingType).toString(16)},0x${(10+item.broadcastingType).toString(16)},0x${item.serviceId.toString(16)},0x${(item.eventId ?? 0).toString(16)}</desiredMatchingID><desiredQualityMode>100</desiredQualityMode><recordDestinationID>HDD</recordDestinationID><recordingFlag>0</recordingFlag></item>`;
    if (item.eventId === undefined || item.eventId === null) xml = xml.replace(/<desiredMatchingID[^>]*>[^<]*<\/desiredMatchingID>/, '');
    if (flags.unmatchedExisting && item.id === '9007199254740993') {
      xml = xml.replace(/<desiredMatchingID[^>]*>[^<]*<\/desiredMatchingID>/, '').replace('<scheduledConditionID>1', '<scheduledConditionID>w1');
    }
    return xml;
  };
  const response = (res, action, inner) => { res.writeHead(200,{'content-type':'text/xml'}); res.end(`<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><u:${action}Response xmlns:u="${soap}">${inner}</u:${action}Response></s:Body></s:Envelope>`); };
  return {
    items: () => items,
    async handle(req, res, url) {
      if (url.pathname === '/__test/reset' && req.method === 'POST') { const chunks=[]; for await(const c of req) chunks.push(c); reset(JSON.parse(Buffer.concat(chunks).toString() || '{}')); res.end('{}'); return true; }
      if (url.pathname === '/__test/state') { res.setHeader('content-type','application/json'); res.end(JSON.stringify({writes, items})); return true; }
      if (url.pathname !== '/XSRS' || req.method !== 'POST') return false;
      const action = String(req.headers.soapaction).split('#')[1]?.replace(/"$/,'');
      const chunks=[]; for await(const c of req) chunks.push(c);
      const text=Buffer.concat(chunks).toString();
      if(action === 'X_GetRecordScheduleList') {
        if(flags.snapshotFailure) { res.writeHead(503); res.end('private-synthetic-error'); return true; }
        if(flags.invalidSnapshot) { response(res,action,'<Result>invalid-synthetic-xml</Result><NumberReturned>0</NumberReturned><TotalMatches>0</TotalMatches><UpdateID>0</UpdateID>'); return true; }
        if(flags.readBackFailure && writes) { res.writeHead(503); res.end('private-synthetic-error'); return true; }
        const offset=Number(get(text,'StartingIndex')), count=Number(get(text,'RequestedCount'));
        const page=items.slice(offset,offset+count);
        response(res,action,`<Result>${escape(wrap(page.map(itemXml).join('')))}</Result><NumberReturned>${page.length}</NumberReturned><TotalMatches>${items.length}</TotalMatches><UpdateID>${update}</UpdateID>`);
      } else if(action === 'X_GetConflictList') {
        response(res,action,`<Result>${escape(wrap(flags.conflict ? '<item id="1"/>' : ''))}</Result>`);
      } else if(action === 'X_CreateRecordSchedule') {
        const data=get(text,'Elements');
        const date=get(data,'scheduledStartDateTime'), duration=Number(get(data,'scheduledDuration'));
        const band=Number(data.match(/broadcastingType="(\d+)"/)?.[1]);
        const service=Number(get(data,'scheduledChannelID'));
        const event=Number(get(data,'desiredMatchingID').split(',').at(-1));
        const conditionId=get(data,'scheduledConditionID') || '1';
        const hour=new Date(Date.parse(date)+9*3600*1000).getUTCHours();
        const id=(18446744073709551000n+BigInt(writes)).toString();
        writes++; update++;
        items.unshift({id, title:`Guide program ${String(hour).padStart(2,'0')} ${service===101 ? 1 : 2}`, startDateTime:date, duration, broadcastingType:band, serviceId:service, eventId:event, storageId:0, conditionId});
        if(flags.dropCreateResponse) req.socket.destroy();
        else response(res,action,`<RecordScheduleID>0x${id}</RecordScheduleID>`);
      } else if(action === 'X_DeleteRecordSchedule') {
        const id=get(text,'RecordScheduleID');
        writes++; update++; items=items.filter(item=>item.id!==id);
        response(res,action,'');
      } else { res.writeHead(404); res.end(); }
      return true;
    },
  };
}
