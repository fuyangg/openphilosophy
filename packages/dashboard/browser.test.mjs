// Run from the repository root after building ophi with the dashboard feature.
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { once } from 'node:events'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import { chromium } from 'playwright'

test('resume a Case, compare conflicting evidence and follow the source in both languages', { timeout: 45000 }, async t => {
  const dir = mkdtempSync(join(tmpdir(), 'ophi-browser-'))
  const exe = process.argv[2] || 'target/debug/ophi'
  const args = ['--db', join(dir, 'test.db')]
  function write(command, input) {
    return JSON.parse(execFileSync(exe, [...args, ...command], { input: JSON.stringify(input) })).data
  }
  let server, browser
  t.after(async () => {
    await browser?.close()
    if (server && server.exitCode === null) {
      server.kill()
      await once(server, 'exit')
    }
    rmSync(dir, { recursive: true, force: true })
  })
  const { id: case_id } = write(['case', 'create'], { title: '连接池超时 · Pool timeouts' })
  const append = (kind, content, references = []) =>
    write(['entry', 'append'], { case_id, kind, content, author: 'test', references })
  const source = append('observation', '处理异常后，两个连接未归还。')
  const lesson = write(['case', 'publish-lesson'], { case_id, author: 'test', lesson: {
    statement: '在 finally 块中归还连接。', applies_when: '处理函数可能抛出异常。',
    limitations: '不覆盖突发流量。', evidence_ids: [source.id],
  } })
  write(['case', 'publish-status'], { case_id, author: 'test', status: {
    conclusions: [{ text: '检查连接释放路径。', entry_ids: [lesson.id] }], completed: [], open_items: [],
  } })
  append('verification', '相同负载下，所有连接均已归还。', [{ target_id: lesson.id, relation: 'verifies' }])
  append('counterexample', '突发流量下仍然出现超时。', [{ target_id: lesson.id, relation: 'contradicts' }])
  const empty = write(['case', 'create'], { title: 'Empty' })
  const active = write(['case', 'create'], { title: 'Dashboard / ' + '长标题'.repeat(22) })
  const record = (kind, content) => write(['entry', 'append'], { case_id: active.id, author: 'agent', kind, content })
  const bug = record('failure', '首次测试发现异常。')
  const check = record('verification', '复现完成。')
  const other = record('observation', '仅用于另一条任务。')
  write(['case', 'publish-status'], { case_id: active.id, author: 'agent', status: {
    conclusions: [],
    completed: [{ text: '修复', entry_ids: [other.id] }],
    open_items: [{ text: '核对回放', entry_ids: [check.id, bug.id] }, { text: '验证', entry_ids: [other.id] }],
  } })
  server = spawn(exe, [...args, 'dashboard', '--port', '0'])
  const [line] = await once(server.stderr, 'data')
  const url = String(line).match(/http:\/\/127\.0\.0\.1:\d+/)[0]
  browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH })
  for (const locale of ['zh-CN', 'en-US']) {
    const page = await browser.newPage({ locale })
    page.setDefaultTimeout(5000)
    const errors = []
    page.on('pageerror', err => errors.push(err))
    await page.goto(url)
    await page.locator('.task-line').first().waitFor()
    const zh = locale === 'zh-CN'
    assert.equal(await page.locator('h1').textContent(), zh ? '探索总览' : 'Investigation overview')
    assert.equal(await page.locator('html').getAttribute('data-theme'), 'dark')
    assert.equal(await page.locator('.summary strong').textContent(), '33%')
    assert.equal(await page.locator('.task-line').count(), 2)
    await page.locator('.segments button').first().click()
    assert.equal(await page.locator('.point').count(), 7)
    await page.locator('.task-line').first().click()
    await page.locator('.trace button:not(.publication)').first().waitFor()
    const sources = await page.locator('.trace button:not(.publication)').allTextContents()
    assert.equal(sources.length, 2)
    assert.match(sources[0], /agent.*首次测试/)
    assert.match(sources[1], /复现完成/)
    async function checkWidth(width) {
      await page.setViewportSize({ width, height: 850 })
      assert.equal(await page.evaluate(() => document.body.scrollWidth), width)
    }
    for (const width of [1280, 1024, 768, 390, 320]) await checkWidth(width)
    await page.locator('.board .more').first().click()
    await page.locator('.board input').fill('验证')
    await page.waitForFunction(() => document.querySelectorAll('.task-line').length === 1)
    assert.match(await page.locator('.task-line').textContent(), /验证/)
    await page.locator('nav button').first().click()
    await page.locator('.task-line').nth(1).waitFor()
    await page.locator('.metric').nth(2).click()
    await page.locator('.task-line').first().waitFor()
    assert.match(await page.locator('.task-line').textContent(), /修复/)
    await page.locator('nav button').nth(2).click()
    await checkWidth(320)
    await page.locator('.heading input').fill('empty')
    assert.equal(await page.locator('.library button').count(), 1)
    await page.locator('.library button').click()
    await page.locator('.summary strong').waitFor()
    assert.equal(await page.locator('.heading select').inputValue(), empty.id)
    assert.equal(await page.locator('.summary strong').textContent(), '—')
    await page.locator('.heading select').selectOption(case_id)
    await page.locator('.task-line').click()
    assert.equal(await page.locator('.summary strong').textContent(), '—')
    assert.match(await page.locator('.summary .freshness').textContent(), /新记录|Newer entries/)
    await page.locator('.trace button:not(.publication)').click()
    await page.locator('.node.selected').waitFor()
    assert.equal(await page.locator('.follow_ups button').count(), 3)
    assert.match(await page.locator('.follow_ups').textContent(), /contradicts.*verifies.*summarizes/s)
    assert.match(await page.locator('dialog').textContent(), /不覆盖突发流量/)
    assert.equal(await page.locator('[data-relation=summarizes] span').textContent(), '检查连接释放路径。')
    for (const width of [1280, 390, 320]) {
      await page.setViewportSize({ width, height: 850 })
      if (process.env.OPHI_SCREENSHOTS) {
        const path = join(process.env.OPHI_SCREENSHOTS, 'evidence-' + locale + '-' + width + '.png')
        await page.screenshot({ path })
      }
      assert.ok(await page.locator('.follow_ups .neighbors').evaluate(el => el.scrollHeight <= el.clientHeight))
      assert.ok(await page.locator('dialog').evaluate(el => el.scrollWidth <= el.clientWidth))
      assert.equal(await page.evaluate(() => document.body.scrollWidth), width)
    }
    await page.locator('.sources button').click()
    await page.locator('dialog pre').waitFor()
    assert.equal(await page.locator('dialog pre').textContent(), source.content)
    await page.locator('dialog .row .more').click()
    await page.locator('[data-relation=contradicts]').click()
    await page.locator('dialog pre').waitFor()
    assert.match(await page.locator('dialog pre').textContent(), /突发流量/)
    await page.keyboard.press('Escape')
    await page.locator('nav button').last().click()
    await page.locator('.records input').fill('突发流量下')
    await page.waitForFunction(() => document.querySelectorAll('button.record').length === 1)
    assert.match(await page.locator('button.record').textContent(), /突发流量下/)
    await page.locator('.language').click()
    await page.locator('.theme').click()
    await page.reload()
    await page.locator('.task-line').first().waitFor()
    assert.equal(await page.locator('html').getAttribute('lang'), zh ? 'en' : 'zh-CN')
    assert.equal(await page.locator('html').getAttribute('data-theme'), 'light')
    await checkWidth(320)
    await page.locator('.theme').click()
    assert.equal(await page.locator('html').getAttribute('data-theme'), 'dark')
    assert.deepEqual(errors, [])
    await page.close()
  }
})
