import { expect, test, type Page } from "@playwright/test";
import { apiPort, devPort, previewPort, bunPort } from "./ports";

const writeToken = "synthetic-write-token-0000000000000000";

async function openFutureProgram(page: Page) {
  await page.goto('/#guide');
  await expect(page.locator('#status')).toHaveText('All reads completed.');
  const day=await page.getByLabel('Date · JST', { exact:true }).inputValue();
  const next=new Date(day+'T12:00:00Z'); next.setUTCDate(next.getUTCDate()+1);
  await page.getByLabel('Date · JST', { exact:true }).fill(next.toISOString().slice(0,10));
  await expect(page.locator('#status')).toHaveText('All reads completed.');
  await page.getByRole('button',{name:'Program: Guide program 00 1',exact:true}).click();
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
  });
}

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
});
