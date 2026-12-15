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
    await page.locator('button.record').first().waitFor()
    const zh = locale === 'zh-CN'
    assert.equal(await page.locator('h1').textContent(), zh ? '探索总览' : 'Investigation overview')
    await page.locator('.segments button').first().click()
    assert.equal(await page.locator('.point').count(), 7)
    await page.locator('.heading select').selectOption(case_id)
    await page.locator('.status summary').first().click()
    await page.locator('.status .ref').click()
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
    await page.reload()
    await page.locator('button.record').first().waitFor()
    assert.equal(await page.locator('html').getAttribute('lang'), zh ? 'en' : 'zh-CN')
    assert.deepEqual(errors, [])
    await page.close()
  }
})
