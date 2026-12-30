import { expect, test, type APIRequestContext, type Page } from "@playwright/test";
import { cancelReservationRequest, createReservationRequest } from "../../packages/api-client/tests/multi-device-fixture";
import { ReservationRecurrence } from "../../packages/api-client/src/index";
import { reservationRequest, unconfirmedRecurrence, withoutRecurrence } from "../../packages/api-client/tests/reservation-fixture";
import { apiPort, devPort, previewPort, bunPort } from "./ports";

const writeToken = "synthetic-write-token-0000000000000000";

const device = "http://127.0.0.1:64211/__test";
const weekdays = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const weekdayOf = (seconds: number) => weekdays[new Date((seconds + 9 * 3600) * 1000).getUTCDay()]!;
const jst = (seconds: number) => new Date((seconds + 9 * 3600) * 1000).toISOString().replace(".000Z", "+09:00");
/** 20:00 JST tomorrow, moved by whole days. */
const evening = (days = 0) => (Math.floor((Date.now() / 1000 + 9 * 3600) / 86400) + 1 + days) * 86400 + 11 * 3600;

async function deviceState(request: APIRequestContext) {
  return (await request.get(`${device}/state`)).json();
}

async function openReservations(page: Page) {
  await page.goto("/#reservations");
  await expect(page.locator("#status")).toHaveText("All reads completed.");
}

async function openFutureProgram(page: Page, recurrence?: "weekly") {
  await page.goto('/#guide');
  await expect(page.locator('#status')).toHaveText('All reads completed.');
  const day=await page.getByLabel('Date · JST', { exact:true }).inputValue();
  const next=new Date(day+'T12:00:00Z'); next.setUTCDate(next.getUTCDate()+1);
  await page.getByLabel('Date · JST', { exact:true }).fill(next.toISOString().slice(0,10));
  await expect(page.locator('#status')).toHaveText('All reads completed.');
  await page.getByRole('button',{name:'Program: Guide program 00 1',exact:true}).click();
  await expect(page.getByRole('combobox',{name:'Repeat',exact:true})).toHaveValue('once');
  if (recurrence) await page.getByRole('combobox',{name:'Repeat',exact:true}).selectOption(recurrence);
  await page.getByRole('button',{name:'Reserve program',exact:true}).click();
  await expect(page.locator('#confirm-reservation')).toBeVisible();
}

for (const port of [devPort, previewPort, bunPort]) {
  test.describe(`Reservation writes on port ${port}`, () => {
    test.use({baseURL:`http://127.0.0.1:${port}`});
    test.beforeEach(async ({request}) => { await request.post('http://127.0.0.1:64211/__test/reset',{data:{}}); });
    test.afterEach(async ({request}) => { await request.post('http://127.0.0.1:64211/__test/reset',{data:{}}); });
    test('creates and cancels a confirmed one-off reservation through the UI',async ({page,request}) => {
      await openFutureProgram(page);
      for (const width of [375, 320]) {
        await page.setViewportSize({ width, height: 900 });
        expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      }
      expect((await (await request.get('http://127.0.0.1:64211/__test/state')).json()).writes).toBe(0);
      await expect(page.locator('#confirm-summary')).toContainText('DR · Internal HDD');
      await page.getByRole('button',{name:'Create reservation',exact:true}).click();
      await expect(page.locator('#write-feedback')).toHaveText('Reservation created and confirmed.');
      await page.getByRole('navigation').getByRole('link',{name:'Reservations',exact:true}).click();
      await expect(page.locator('#reservation-list article')).toHaveCount(6);
      await page.getByRole('button',{name:'Reservation: Guide program 00 1',exact:true}).click();
      await page.locator('#reservation-action').click();
      await expect(page.locator('#confirm-title')).toHaveText('Cancel reservation?');
      await page.locator('#confirm-reservation-action').click();
      await expect(page.locator('#write-feedback')).toHaveText('Reservation cancelled and confirmed.');
      await expect(page.locator('#reservation-list article')).toHaveCount(5);
      expect((await (await request.get('http://127.0.0.1:64211/__test/state')).json()).writes).toBe(2);
    });
    test('reserves a program found by searching the whole guide',async ({page,request}) => {
      await page.goto('/#guide');
      await expect(page.locator('#status')).toHaveText('All reads completed.');
      await page.getByLabel('Search all upcoming programs').fill('ﾆｭｰｽ');
      await page.getByLabel('Broadcasts to search').selectOption('2');
      await page.getByRole('button',{name:'Search',exact:true}).click();
      await page.locator('#program-matches article').last().getByRole('button').click();
      await page.getByRole('button',{name:'Reserve program',exact:true}).click();
      await page.getByRole('button',{name:'Create reservation',exact:true}).click();
      await expect(page.locator('#write-feedback')).toHaveText('Reservation created and confirmed.');
      await expect(page.locator('#program-matches article').first()).toBeVisible();
      expect((await (await request.get('http://127.0.0.1:64211/__test/state')).json()).writes).toBe(1);
    });
    test('checks conflicts before dispatch and does not repeat a failed action',async ({page,request}) => {
      await request.post('http://127.0.0.1:64211/__test/reset',{data:{conflict:true}});
      await openFutureProgram(page);
      await page.getByRole('button',{name:'Create reservation',exact:true}).click();
      await expect(page.locator('#confirm-error')).toContainText('conflicted');
      await expect(page.locator('#confirm-reservation-action')).toBeDisabled();
      expect((await (await request.get('http://127.0.0.1:64211/__test/state')).json()).writes).toBe(0);
    });
    test('reports an unknown result when read-back fails without sending another create',async ({page,request}) => {
      await request.post('http://127.0.0.1:64211/__test/reset',{data:{readBackFailure:true}});
      await openFutureProgram(page);
      await page.getByRole('button',{name:'Create reservation',exact:true}).click();
      await expect(page.locator('#confirm-error')).toContainText('result is unknown');
      await expect(page.locator('#confirm-error')).not.toContainText('private-synthetic-error');
      await expect(page.locator('#confirm-reservation-action')).toBeDisabled();
      expect((await (await request.get('http://127.0.0.1:64211/__test/state')).json()).writes).toBe(1);
    });
    test('creates with an existing recurring reservation that has no program matching identity',async ({page,request}) => {
      await request.post('http://127.0.0.1:64211/__test/reset',{data:{unmatchedExisting:true}});
      await openFutureProgram(page);
      await page.getByRole('button',{name:'Create reservation',exact:true}).click();
      await expect(page.locator('#write-feedback')).toHaveText('Reservation created and confirmed.');
      const state=await (await request.get('http://127.0.0.1:64211/__test/state')).json();
      expect(state.writes).toBe(1);
      expect(state.items[0].conditionId).toBe('1');
      expect(state.items.some((item:{id:string})=>item.id==='9007199254740993')).toBe(true);
    });
    test('reports invalid preflight data without claiming an unknown write result',async ({page,request}) => {
      await request.post('http://127.0.0.1:64211/__test/reset',{data:{invalidSnapshot:true}});
      await openFutureProgram(page);
      await page.getByRole('button',{name:'Create reservation',exact:true}).click();
      await expect(page.locator('#confirm-error')).toContainText('No reservation change was sent');
      await expect(page.locator('#confirm-error')).not.toContainText('result is unknown');
      expect((await (await request.get('http://127.0.0.1:64211/__test/state')).json()).writes).toBe(0);
    });
    test('confirms a lost create response by reading back instead of resending',async ({page,request}) => {
      await request.post('http://127.0.0.1:64211/__test/reset',{data:{dropCreateResponse:true}});
      await openFutureProgram(page);
      await page.getByRole('button',{name:'Create reservation',exact:true}).click();
      await expect(page.locator('#write-feedback')).toHaveText('Reservation created and confirmed.');
      expect((await (await request.get('http://127.0.0.1:64211/__test/state')).json()).writes).toBe(1);
    });
    test('creates, lists, rejects a duplicate of, and cancels a weekly series', async ({ page, request }) => {
      await openFutureProgram(page, 'weekly');
      const weekday = weekdayOf(Math.floor(Date.now() / 1000) + 86400);
      const slot = `${weekday} at 00:00 JST`;
      await expect(page.locator('#confirm-title')).toHaveText('Create weekly reservation?');
      await expect(page.locator('#confirm-program')).toContainText(`00:00 JST (${weekday})`);
      await expect(page.locator('#confirm-summary')).toContainText(`Every ${slot}`);
      expect((await deviceState(request)).writes).toBe(0);
      await page.getByRole('button', { name: 'Create weekly reservation', exact: true }).click();
      await expect(page.locator('#write-feedback')).toHaveText('Weekly reservation created and confirmed.');
      const { items: [created] } = await deviceState(request);
      expect(created.conditionId).toBe(`w${weekdays.indexOf(weekday) || 7}`);

      await page.goto('about:blank');
      await openFutureProgram(page, 'weekly');
      await page.getByRole('button', { name: 'Create weekly reservation', exact: true }).click();
      await expect(page.locator('#confirm-error')).toContainText('weekly slot is already reserved');
      await expect(page.locator('#confirm-reservation-action')).toBeDisabled();
      expect((await deviceState(request)).writes).toBe(1);

      await page.reload();
      await openReservations(page);
      const row = page.getByRole('button', { name: 'Reservation: Guide program 00 1', exact: true });
      await expect(row).toContainText(`Repeat: Weekly · ${weekday} 00:00 JST`);
      await row.click();
      await expect(page.locator('#detail-fields')).toContainText(`Weekly · ${weekday} 00:00 JST`);
      await page.getByRole('button', { name: 'Cancel weekly series', exact: true }).click();
      await expect(page.locator('#confirm-title')).toHaveText('Cancel the whole weekly series?');
      await expect(page.locator('#confirm-summary')).toContainText(`whole series, every ${slot}, not just one broadcast`);
      expect((await deviceState(request)).writes).toBe(1);
      await page.locator('#confirm-reservation-action').click();
      await expect(page.locator('#write-feedback')).toHaveText('Weekly series cancelled and confirmed.');
      await expect(page.locator('#reservation-list article')).toHaveCount(5);
      expect((await deviceState(request)).writes).toBe(2);
    });
  });
}

test.describe('Recurrence in the reservation list', () => {
  test.beforeEach(async ({ request }) => { await request.post(`${device}/reset`, { data: {} }); });
  test.afterEach(async ({ request }) => { await request.post(`${device}/reset`, { data: {} }); });
  const ids = ['9007199254740993', '9007199254740994', '9007199254740995', '9007199254740996', '9007199254740997'];
  const patch = (...changes: object[]) => ({ patch: Object.fromEntries(changes.map((change, index) => [ids[index], change])) });
  const open = (page: Page, index: number) => page.getByRole('button', { name: `Reservation: Synthetic reservation ${index}`, exact: true }).click();

  test('shows every rule and offers cancellation only for one-time and weekly entries', async ({ page, request }) => {
    const rules = ['1', 'd', 'w15', 'w16', 'x-unrecognized'];
    await request.post(`${device}/reset`, { data: patch(...rules.map((conditionId, day) => ({ conditionId, startDateTime: jst(evening(day)) }))) });
    const listed = page.waitForRequest('**/nasne.v1.ProgramService/ListReservations');
    await openReservations(page);
    expect(reservationRequest((await listed).postDataBuffer()!).includeRecurrence).toBe(true);
    const labels = ['One time', 'Daily', 'Monday to Friday', 'Monday to Saturday', 'Unknown'];
    for (const [index, label] of labels.entries()) {
      await expect(page.locator('#reservation-list article').nth(index)).toContainText(`Repeat: ${label}`);
      await open(page, index + 1);
      await expect(page.locator('#detail-fields')).toContainText(label);
      await expect(page.locator('#reservation-action')).toBeVisible({ visible: index === 0 });
      await expect(page.locator('#recurrence-field')).toBeHidden();
      if (index === 0) await expect(page.locator('#recurrence-note')).toBeHidden();
      else await expect(page.locator('#recurrence-note')).toContainText(index === 4 ? 'repeat rule is unknown' : 'display only');
      await page.getByRole('button', { name: 'Close', exact: true }).click();
    }
  });

  test('keeps the list and shows unknown when recurrence rules cannot be read', async ({ page, request }) => {
    await request.post(`${device}/reset`, { data: { snapshotFailure: true, ...patch({ startDateTime: jst(evening()) }) } });
    await openReservations(page);
    await expect(page.locator('#reservation-list article')).toHaveCount(5);
    await expect(page.locator('#reservation-list').getByText('Repeat: Unknown', { exact: true })).toHaveCount(5);
    await expect(page.locator('#reservation-list')).not.toContainText('One time');
    await open(page, 1);
    await expect(page.locator('#reservation-action')).toBeHidden();
    await expect(page.locator('#recurrence-note')).toContainText('repeat rule is unknown');
  });

  for (const [name, eventId] of [['event ID 65536', 65536], ['no event ID', null]] as const) {
    test(`cancels a past weekly series without a target program (${name})`, async ({ page, request }) => {
      const start = evening(-10);
      const conditionId = `w${weekdays.indexOf(weekdayOf(start)) || 7}`;
      await request.post(`${device}/reset`, { data: patch({ conditionId, eventId, startDateTime: jst(start) }) });
      await openReservations(page);
      await open(page, 1);
      await page.getByRole('button', { name: 'Cancel weekly series', exact: true }).click();
      await expect(page.locator('#confirm-summary')).toContainText(`every ${weekdayOf(start)} at 20:00 JST`);
      const sent = page.waitForRequest('**/nasne.v1.ReservationService/CancelReservation');
      await page.locator('#confirm-reservation-action').click();
      const cancel = cancelReservationRequest((await sent).postDataBuffer()!);
      expect(cancel.expectedRecurrence).toBe(ReservationRecurrence.WEEKLY);
      expect(cancel.expectedEventId).toBe(eventId ?? undefined);
      await expect(page.locator('#write-feedback')).toHaveText('Weekly series cancelled and confirmed.');
      await expect(page.locator('#reservation-list article')).toHaveCount(4);
      expect((await deviceState(request)).writes).toBe(1);
    });
  }

  test('does not offer to cancel a weekly series whose slot is on air', async ({ page, request }) => {
    const start = Math.floor(Date.now() / 1000) - 600;
    const conditionId = `w${weekdays.indexOf(weekdayOf(start)) || 7}`;
    await request.post(`${device}/reset`, { data: patch({ conditionId, startDateTime: jst(start) }) });
    await openReservations(page);
    await open(page, 1);
    await expect(page.locator('#detail-fields')).toContainText('Weekly');
    await expect(page.locator('#reservation-action')).toBeHidden();
  });

  test('rejects a series that changed after it was listed', async ({ page, request }) => {
    const start = evening();
    const conditionId = `w${weekdays.indexOf(weekdayOf(start)) || 7}`;
    await request.post(`${device}/reset`, { data: patch({ conditionId, startDateTime: jst(start) }) });
    await openReservations(page);
    await open(page, 1);
    await page.locator('#reservation-action').click();
    await request.post(`${device}/reset`, { data: patch({ conditionId: '1', startDateTime: jst(start) }) });
    await page.locator('#confirm-reservation-action').click();
    await expect(page.locator('#confirm-error')).toContainText('could not be changed');
    expect((await deviceState(request)).writes).toBe(0);
  });

  test('rejects a weekly request for a slot that a later target already reserves', async ({ page, request }) => {
    const start = evening(7) - 20 * 3600;
    const conditionId = `w${weekdays.indexOf(weekdayOf(start)) || 7}`;
    await request.post(`${device}/reset`, { data: patch({ conditionId, startDateTime: jst(start) }) });
    await openFutureProgram(page, 'weekly');
    await page.getByRole('button', { name: 'Create weekly reservation', exact: true }).click();
    await expect(page.locator('#confirm-error')).toContainText('weekly slot is already reserved');
    expect((await deviceState(request)).writes).toBe(0);
  });

  test('reports a weekly request that an older API records only once', async ({ page, request }) => {
    await page.route('**/nasne.v1.ReservationService/CreateReservation', async route => {
      const body = route.request().postDataBuffer()!;
      expect(createReservationRequest(body).recurrence).toBe(ReservationRecurrence.WEEKLY);
      const response = await route.fetch({ postData: withoutRecurrence(body) });
      await route.fulfill({ response, body: unconfirmedRecurrence(await response.body()) });
    });
    await openFutureProgram(page, 'weekly');
    await page.getByRole('button', { name: 'Create weekly reservation', exact: true }).click();
    await expect(page.locator('#confirm-error')).toContainText('not confirmed as weekly');
    await expect(page.locator('#confirm-reservation-action')).toBeDisabled();
    await expect(page.locator('#write-feedback')).toBeHidden();
    const state = await deviceState(request);
    expect(state.writes).toBe(1);
    expect(state.items[0].conditionId).toBe('1');
  });
});

test("creates, lists, and cancels a weekly series through the API", async ({ request }) => {
  const device = "http://127.0.0.1:64211/__test";
  await request.post(`${device}/reset`, { data: {} });
  const call = async (method: string, data: object) => {
    const response = await request.post(`http://127.0.0.1:${apiPort}/nasne.v1.${method}`, {
      data: { deviceId: "synthetic", ...data },
      headers: { authorization: `Bearer ${writeToken}`, "connect-protocol-version": "1" },
    });
    return response.json();
  };
  const start = Math.floor(Date.now() / 1000) + 3600;
  const guide = await call("ProgramService/GetProgramGuide", {
    broadcastingType: 2, startTime: String(start), endTime: String(start + 86400),
  });
  const program = guide.programs.find((item: { startTime: string }) => Number(item.startTime) > start);
  const { broadcastingType, networkId, transportStreamId, serviceId, eventId, startTime, durationSeconds } = program;
  const weekly = "RESERVATION_RECURRENCE_WEEKLY";
  const create = () => call("ReservationService/CreateReservation", {
    operationId: crypto.randomUUID(), broadcastingType, networkId, transportStreamId, serviceId, eventId,
    startTime, durationSeconds, recurrence: weekly,
  });
  const created = await create();
  expect(created.recurrence).toBe(weekly);
  expect((await create()).code).toBe("already_exists");
  const state = await (await request.get(`${device}/state`)).json();
  const weekday = new Date((Number(startTime) + 9 * 3600) * 1000).getUTCDay() || 7;
  expect(state.items[0].conditionId).toBe(`w${weekday}`);
  const recurrences = async () => (await call("ProgramService/ListReservations", { includeRecurrence: true }))
    .reservations.map((item: { recurrence: string }) => item.recurrence);
  expect((await recurrences())[0]).toBe(weekly);
  const cancel = (expectedRecurrence?: string) => call("ReservationService/CancelReservation", {
    operationId: crypto.randomUUID(), reservationId: created.reservationId, expectedStartTime: startTime,
    expectedServiceId: serviceId, expectedEventId: eventId, expectedBroadcastingType: broadcastingType,
    expectedDurationSeconds: durationSeconds, expectedRecurrence,
  });
  expect((await cancel()).code).toBe("failed_precondition");
  expect((await cancel(weekly)).reservationId).toBe(created.reservationId);
  expect(await recurrences()).not.toContain(weekly);
  expect((await (await request.get(`${device}/state`)).json()).writes).toBe(2);
  await request.post(`${device}/reset`, { data: {} });
});

test.describe("Japanese reservation controls", () => {
  test.use({ locale: "ja-JP" });
  test.beforeEach(async ({ request }) => {
    await request.post("http://127.0.0.1:64211/__test/reset", { data: {} });
  });
  test.afterEach(async ({ request }) => {
    await request.post("http://127.0.0.1:64211/__test/reset", { data: {} });
  });

  test("creates and cancels using translated confirmations and feedback", async ({ page }) => {
    await page.goto("/#guide");
    await expect(page.locator("#status")).toHaveText("すべての読み込みが完了しました。");
    const date = page.getByLabel("日付 · 日本標準時", { exact: true });
    const tomorrow = new Date(`${await date.inputValue()}T12:00:00Z`);
    tomorrow.setUTCDate(tomorrow.getUTCDate() + 1);
    await date.fill(tomorrow.toISOString().slice(0, 10));
    await expect(page.locator("#status")).toHaveText("すべての読み込みが完了しました。");
    await page.getByRole("button", { name: "番組: Guide program 00 1", exact: true }).click();
    await page.getByRole("button", { name: "録画予約する", exact: true }).click();
    await expect(page.locator("#confirm-title")).toHaveText("録画予約を作成しますか？");
    await expect(page.locator("#confirm-summary")).toContainText("内蔵 HDD");
    let release!: () => void;
    const pending = new Promise<void>(resolve => { release = resolve; });
    await page.route("**/nasne.v1.ReservationService/CreateReservation", async route => {
      await pending;
      await route.continue();
    });
    await page.getByRole("button", { name: "録画予約を作成", exact: true }).click();
    await expect(page.locator("#language")).toBeDisabled();
    release();
    await expect(page.locator("#write-feedback")).toHaveText("録画予約を作成し、結果を確認しました。");
    await expect(page.locator("#language")).toBeEnabled();
    await page.getByRole("navigation").getByRole("link", { name: "録画予約", exact: true }).click();
    await page.getByRole("button", { name: "録画予約: Guide program 00 1", exact: true }).click();
    await page.locator("#reservation-action").click();
    await expect(page.locator("#confirm-title")).toHaveText("録画予約を取り消しますか？");
    await page.locator("#confirm-reservation-action").click();
    await expect(page.locator("#write-feedback")).toHaveText("録画予約を取り消し、結果を確認しました。");
  });

  test("creates and cancels a weekly series with translated confirmations", async ({ page }) => {
    await page.goto("/#guide");
    await expect(page.locator("#status")).toHaveText("すべての読み込みが完了しました。");
    const date = page.getByLabel("日付 · 日本標準時", { exact: true });
    const tomorrow = new Date(`${await date.inputValue()}T12:00:00Z`);
    tomorrow.setUTCDate(tomorrow.getUTCDate() + 1);
    const slot = `毎週${"日月火水木金土"[tomorrow.getUTCDay()]}曜日 00:00 JST`;
    await date.fill(tomorrow.toISOString().slice(0, 10));
    await expect(page.locator("#status")).toHaveText("すべての読み込みが完了しました。");
    await page.getByRole("button", { name: "番組: Guide program 00 1", exact: true }).click();
    await page.getByRole("combobox", { name: "繰り返し", exact: true }).selectOption("weekly");
    await page.getByRole("button", { name: "録画予約する", exact: true }).click();
    await expect(page.locator("#confirm-summary")).toContainText(slot);
    await page.getByRole("button", { name: "毎週の録画予約を作成", exact: true }).click();
    await expect(page.locator("#write-feedback")).toHaveText("毎週の録画予約を作成し、結果を確認しました。");
    await page.getByRole("navigation").getByRole("link", { name: "録画予約", exact: true }).click();
    await page.getByRole("button", { name: "録画予約: Guide program 00 1", exact: true }).click();
    await page.locator("#reservation-action").click();
    await expect(page.locator("#confirm-title")).toHaveText("毎週の録画予約全体を取り消しますか？");
    await expect(page.locator("#confirm-summary")).toContainText(`1回分だけでなく、${slot}`);
    await page.locator("#confirm-reservation-action").click();
    await expect(page.locator("#write-feedback")).toHaveText("毎週の録画予約全体を取り消し、結果を確認しました。");
  });
});
