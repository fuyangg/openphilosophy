# OpenPhilosophy dashboard

The read-only dashboard is built into the release executable. No Node.js, Rust, CDN or
separate web server is needed to run it. The UI follows the browser language (Chinese or English). Use EN or 中文 to switch.
The default theme is pixel neon at night. Use the sun or moon in the header to switch
between light and dark. The browser saves the language and theme locally when storage
is available. Original records remain unchanged.

![Task progress and recent activity in the dark theme, using synthetic Cases](assets/dashboard-neon.png)

The preview uses sample data. To try the current checkout from the repository root
with Node.js 24, stable Rust and a C compiler, supply your existing database path.

```sh
npm --prefix packages/dashboard ci
npm --prefix packages/dashboard run build
cargo run --locked --features dashboard --bin ophi -- --db /path/to/history.db dashboard
```

## Run a binary

Choose the matching archive and its adjacent SHA-256 file from the
[release assets](https://github.com/fuyangg/openphilosophy/releases) when available.
The Linux x86_64 build targets Ubuntu 24.04 or compatible systems. On Linux:

```sh
sha256sum -c ophi-linux-x86_64.tar.gz.sha256
tar xzf ophi-linux-x86_64.tar.gz
./ophi-linux-x86_64/ophi --db /path/to/history.db dashboard
```

On macOS use `shasum -a 256 -c` and extract the Darwin archive. On Windows compare
`Get-FileHash` with the checksum, extract the zip and run
`.\ophi.exe --db C:\path\to\history.db dashboard` from the extracted folder.
The executable also contains all standard CLI commands. MCP remains a separate install.

Open **http://127.0.0.1:8787/** and use Ctrl+C to stop. Set `dashboard --port 9000`
to change the port. Supply an existing v1/v2 database. For a new one, use
`./ophi --db history.db case create --title "My first investigation"` first.
The dashboard never creates or migrates a database.

## Run a container

Use the Linux x86_64 image from a dashboard-enabled release, or load an offline
image with `docker load -i ophi-docker.tar.gz`. Substitute its tag for `ophi:local` below.
Use a dedicated directory with a readable history.db. On Linux run as the
file owner when using a private database. Keep other containers on the network trusted.

```sh
docker run --rm --read-only --user "$(id -u):$(id -g)" \
  -p 127.0.0.1:8787:8787 \
  --mount type=bind,src=/absolute/path/to/data,dst=/data,readonly ophi:local
```

The default image user is non-root. The container listens on all its interfaces
so Docker can forward the port. Do not expose it on a public interface.
For a different filename append `--db /data/other.db dashboard --container` to the command.

## Scope and navigation

- This is a local viewer without authentication. Anyone who can reach the API can
  read **all Cases** in the selected database. Case selection is a display filter.
  Share the executable or image separately from private data.
- Overview (总览) shows open and completed tasks, recent entries and activity through
  the last recorded UTC day. Choose a Case to scope the tasks, entries and charts.
  The Case count always covers the whole library. References count outgoing links
  and authors count distinct author strings.
- Progress is the completed item count divided by completed plus open items, summed
  across the latest published status of each Case in scope. Conclusions are separate.
  A dash means there are no published tasks. These counts describe the current
  reports. They do not measure effort, track live agents or deduplicate similar tasks
  across Cases. A newer-entry marker means work was recorded after publication.
- Tasks (任务) searches the selected section using case-sensitive literal text. Search
  filters the rows and keeps the progress totals for the selected scope. Expand a row
  to see its own cited entries in timestamp order. Follow a step to view the original
  and any later references, or open the full publication.
- Cases (案例库) filters Case titles. Entries (记录) searches literal, case-sensitive
  content in reverse append order, 20 previews per page. Open a record to read its
  full text and follow references.
- Use Refresh to pick up new writes. Overview aggregates scan the database. The
  task list, counts and recent entries are read separately. If a status changes
  during pagination, refresh to restart from the latest publication.

## Build and share

From the repository root with Node.js 24, Python 3.9+, stable Rust and a C compiler:

```sh
python3 scripts/package.py
python3 packages/dashboard/smoke.py target/release/ophi
```

Windows uses `target/release/ophi.exe`. For UI development run
`npm --prefix packages/dashboard ci`, then repeat
`npm --prefix packages/dashboard run build` and
`cargo build --features dashboard --locked` after edits. The default Cargo build
remains CLI-only.

On Linux, `python3 scripts/package.py --docker` builds the same archive in
`target/dist/` and assembles `ophi:local` from the release executable.
To send a local image offline:

```sh
docker save ophi:local | gzip > ophi-docker.tar.gz
```

A published versioned GitHub release runs the distribution workflow for Linux x86_64,
macOS arm64 and Windows x86_64, and tags the Linux image as
`ghcr.io/fuyangg/openphilosophy:<release-tag>`. Registry visibility depends on package settings.

## Trace evidence

Open a status citation or an entry. In the evidence map, arrows point toward the
cited entry. The left column contains sources and the right column shows up to
100 incoming references, newest first. Select any node to move to that entry.
Reported checks, counterexamples and revisions can coexist. A structured lesson
also shows its scope and limitations. External lesson locators remain unresolved.

## 中文快速上手

解压后运行 `./ophi --db /你的路径/history.db dashboard`，访问
[本机网页](http://127.0.0.1:8787/)。Windows 下使用 `ophi.exe`。
默认使用深色像素霓虹主题，右上角可以切换深浅模式和中英文。

总览按各案例最新发布的状态汇总，完成率为已完成条数除以待办与已完成条数之和。
结论单独展示。没有已发布任务时显示短横线。进度表示当前报告中任务的完成比例，
无法直接反映工作量或正在运行的 Agent。看到“发布后有新记录”时，可先查看最近动态。
点击刷新按钮读取其他会话写入的新记录。

在任务页选择待办、已完成或结论，在当前分类内按原文搜索。展开任务可以按时间查看
它引用的证据、作者和发布状态。点击任一记录进入证据关系图。
箭头指向被引用的记录。左侧列出来源，右侧列出最近 100 个后续引用。
可以继续点击任一节点，查看验证、反例和修订，或复制当前记录 ID 供 CLI 查询。

服务没有登录验证，连接者可读取所选数据库的所有案例。请仅绑定本机端口。
使用 Docker 时按上面的命令只读挂载数据库目录，确保容器用户有读取权限。
分享程序或离线镜像时，数据库应单独保管。

## Browser checks

After building the dashboard and debug binary, install the browser used by the test
with `packages/dashboard/node_modules/.bin/playwright install chromium --only-shell`
and run `node packages/dashboard/browser.test.mjs`. Pass the binary path as the first
argument to test a release build. Fixtures use a separate temporary database.
