# Install Glyph

Get the files from the [Glyph v0.1.0 release](https://github.com/Overhumannn/Glyph/releases/tag/v0.1.0). The packages below are ready to run.

## Windows

1. Download [Glyph-0.1.0-windows-x64-setup.exe](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-windows-x64-setup.exe).
2. Run the installer. The builds are unsigned, and Windows may show a publisher notice.
3. Open **Glyph** from the Start menu or the desktop shortcut.

For a portable copy, [download the ZIP](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-windows-x64.zip), extract all its files into one folder, and open `GlyphHome.exe` there.

## Linux

Packages target x86-64 and were checked on Ubuntu 24.04. The desktop client needs a working Vulkan driver and an X11 or supported Wayland session. The AppImage requires glibc compatibility with Ubuntu 24.04.

**Ubuntu DEB.** Download the [DEB package](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-linux-amd64.deb). Open a terminal in your download folder and run the following command. Then open **Glyph** from the applications menu.

~~~sh
sudo apt install ./Glyph-0.1.0-linux-amd64.deb
~~~

**AppImage.** Download the [AppImage](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-linux-x86_64.AppImage). In your file manager, make it executable in the file properties and open it. The terminal commands below do the same from the download folder.

~~~sh
chmod +x Glyph-0.1.0-linux-x86_64.AppImage
./Glyph-0.1.0-linux-x86_64.AppImage
~~~

## Web

1. Download and extract the [web ZIP](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-web.zip).
2. Open `Glyph.html` in Chrome, Edge, or Firefox. The editor works offline.
3. Use **Open a file** or **New document**. To keep a portable copy, use **Save file** and keep the downloaded `.glyph` file.

Your browser stores drafts in its current profile. Clearing browser data, switching profiles, or using a restricted browsing session can make those drafts unavailable.

## macOS

Desktop support for macOS and compatibility with Safari are planned.

Use the [release checksums](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/SHA256SUMS.txt) to verify a download. [Release SBOM](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/SBOM.cdx.json) · [User guide](user-guide.md)
