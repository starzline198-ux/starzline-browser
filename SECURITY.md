# Security

**Please don't report security problems in a public issue.**

Use GitHub's private form: open the **Security** tab of this repository and choose **Report a vulnerability**. Only the maintainer can see it.

Helpful things to include: the Starzline version (menu, then Settings, then About), your Windows version, what an attacker could do, and the steps to show it.

This is a small project run in spare time. You can expect a first answer within a week. Once there's a fix, the report is published with credit to you, unless you'd rather not be named.

## What's covered
The latest release, on Windows 10 (1809) or newer. That includes the browser, Orb, Shield, the installer and Starzline Files.

## What isn't
- The web engine. Starzline shows pages with Microsoft WebView2, which Microsoft updates separately. Report engine bugs to [Microsoft](https://msrc.microsoft.com/) or [Chromium](https://www.chromium.org/Home/chromium-security/reporting-security-bugs/).
- Attacks that need someone already running programs as you on your PC.

## What Orb can and can't promise
Orb works on pages that may be trying to trick it. The questions it asks come from code, not from the AI, and show exactly what would be typed, searched for or opened. Once it has read one site, taking anything to another needs your yes each time.

Small gaps remain. Orb can follow links within a single site, and open search results, without asking, so which one it picks could say a little about what it has read. Card and code boxes are recognised by their names and labels, so an unusual one can be missed. Reports about either are welcome.

## Good to know
Starzline looks for a new version when it opens and once a day, and installs it when you choose Update. Each release comes with a note signed by a key that is kept off GitHub. Starzline checks the signature, the version, the size and the SHA-256 of the setup file before running it, so a changed download is refused even if someone took over the page it came from.
