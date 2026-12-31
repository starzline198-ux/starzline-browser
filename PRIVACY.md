# Privacy

Starzline has no accounts, no servers and no way to see what you do. This page lists everything that leaves your PC, and when.

**In short**
- Starzline itself sends no usage data, crash reports or statistics. It asks GitHub whether there's a new version, and you can turn that off.
- Websites you open get what any browser sends them.
- Your search engine gets what you type in the address bar, unless you turn suggestions off.
- Microsoft makes the web engine inside Starzline, and that engine may send some data to Microsoft.

## What Starzline sends

**Search suggestions.** While you type words in the address bar, they go to the search engine you chose (Google, DuckDuckGo, Brave Search or Ecosia) to fetch suggestions. Addresses, anything with an @, and long text are not sent. Bing and custom search addresses get no suggestions. It is always off in private windows. Turn it off under Settings, General.

**Updates.** When Starzline opens, and once a day while it's open, it fetches a small file from this project's GitHub releases that says what the newest version is. If you choose Update, it downloads the setup file from there too. Nothing about you or your copy is included, but GitHub sees your internet address, as any website does. Turn it off under Settings, About.

**Site icons.** To show a sharp icon, Starzline asks for up to four of the icon addresses a page lists, without cookies.

**Google accounts button.** On Google Search, Gmail, Drive, Calendar and your Google account page, Starzline asks Google which accounts are signed in, so the toolbar can show them. The names, addresses and pictures are kept on your PC only. This never happens in private windows.

**Addresses you type.** Starzline tries https first. If a site doesn't answer that way, it tries http, and the address bar then says "Not secure".

**Setup.** If Microsoft WebView2 is missing, setup downloads it from Microsoft and checks Microsoft's signature before running it. Windows 11 already has it.

## Shield

Shield's block lists are built into Starzline. It sends nothing and downloads nothing.

## Microsoft

Starzline shows web pages with Microsoft WebView2, the engine behind Edge. Its safety check, SmartScreen, is on: it may send Microsoft the addresses of sites and details of files you download, to warn you about dangerous ones. WebView2 may also send Microsoft its own diagnostic data, following your Windows privacy settings. See [Microsoft's privacy statement](https://privacy.microsoft.com/privacystatement).

## What stays on your PC

Bookmarks, history, downloads, settings, open tabs and saved passwords are kept in `%LOCALAPPDATA%\Starzline`. Passwords are encrypted by Windows for your account, so another Windows user can't read them, but a program running as you could.

Clear them with **Clear browsing data** in Settings. When you uninstall, setup asks whether to delete them.

## Private windows

A private window saves no history, cookies or passwords once it's closed. Files you download stay. It does **not** make you anonymous: websites, your employer and your internet provider can still see what you do.

## Extensions

An extension you add can see and send whatever its permissions allow. Starzline lists them in plain words before you add it.

The popular ones on the Extensions page come from their makers' pages on GitHub. Starzline contacts GitHub when you press Add, and when you open that page with one of them already added, to see if there's a newer version. GitHub sees your internet address then.

## Starzline Files

The file explorer sends nothing anywhere.

## This project's pages

The website is hosted by Cloudflare and the downloads by GitHub, and they can see visitors' network addresses. The website has no cookies, no analytics, and loads nothing from anywhere else.

## Changes

Changes to this page are listed in the [changelog](CHANGELOG.md). Questions: open an [issue](../../issues).
