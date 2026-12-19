import { expect, test, type Page } from "@playwright/test";
import { devPort, previewPort, bunPort } from "./ports";

async function openFutureProgram(page: Page) {
  await page.goto('/#guide');
  await expect(page.locator('#status')).toHaveText('All reads completed.');
  const day=await page.getByLabel('Date · JST', { exact:true }).inputValue();
  const next=new Date(day+'T12:00:00Z'); next.setUTCDate(next.getUTCDate()+1);
  await page.getByLabel('Date · JST', { exact:true }).fill(next.toISOString().slice(0,10));
  await page.getByRole('combobox', {name:'Time · JST',exact:true}).selectOption('0');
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
