# Install Cakrawala

Version 0.1.0 is an early preview. The project file and the commands can still change, and the security tests are not finished, so do not run projects from people you do not trust.

Nothing is installed in the usual sense: you unpack one folder and start the program in it. Everything that it needs comes along, also for steps in Python and SQL. It works without an account, and your data stays on your computer.

Download the file for your computer from the [releases](https://github.com/DhannyoPutta/project-cakra/releases):

| Your computer | The file |
|---|---|
| Windows 10 or 11, 64 bit | `cakrawala-0.1.0-windows-x64.zip` |
| Mac with an Apple processor (M1 or newer), macOS 12 or newer | `cakrawala-0.1.0-mac-arm64.zip` |
| Linux on a usual PC, from about 2022 on, such as Ubuntu 22.04, Debian 12 or Fedora 36 | `cakrawala-0.1.0-linux-x64.tar.gz` |

Macs with an Intel processor and computers with an ARM processor and Windows or Linux have no download yet. There you can [build it yourself](../README.md#build-it-yourself).

**Windows and the Mac warn you the first time.** That is because the files are not signed: a signature costs money every year, and this is a preview. The warning says that they do not know who made the program, and not that they found something. To be sure that you have the right file, [compare its sum](#is-it-the-right-file).

## Windows

1. Click the downloaded file with the right button, choose "Extract All…", and pick a folder where it can stay. Do not start it from inside the zip file.
2. In that folder, open `cakrawala-app.exe`.
3. Windows says "Windows protected your PC". Click "More info", then "Run anyway". It asks only once.

## Mac

1. Open the downloaded file, and move Cakrawala into the folder Applications.
2. Open it. The Mac says that it could not check it. Click "Done", and not "Move to Trash".
3. Open System Settings, then "Privacy & Security". Further down it says that Cakrawala was blocked. Click "Open Anyway". It asks only once.

## Linux

```sh
tar xzf cakrawala-0.1.0-linux-x64.tar.gz
cakrawala-0.1.0-linux-x64/cakrawala-app
```

It needs GTK 3 and OpenGL ES, which a usual desktop has. On a very small system: `sudo apt install libgtk-3-0 libgles2`.

## The first minute

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="pictures/start-dark.png">
  <img src="pictures/start-light.png" alt="The start screen: begin with a file, make a new project or open one, and below that three examples drawn as steps with wires.">
</picture>

- **Begin with a file** makes a project around a file of yours and shows it at once. The file is copied, and the original stays as it is.
- **Or open the example Café** and press Run. The first time it asks whether the steps in Python may run, and then it downloads the Python packages that they use. That takes a few minutes and needs the internet once.

New projects are in the folder `Cakrawala` in your home folder. [How to use it](GUIDE.md) explains the rest.

## In the terminal

The same folder has the program `cakrawala`, which does everything without a window:

```sh
cakrawala-0.1.0-linux-x64/cakrawala preflight FOLDER    # how heavy is this project? Runs nothing
```

On a Mac it is in `/Applications/Cakrawala.app/Contents/MacOS`. `cakrawala doctor` says what is there and what is missing.

## Is it the right file?

Beside each download is a small file that ends in `.sha256`. The sum in it has to be the same as the one of your file:

| | |
|---|---|
| Windows | `Get-FileHash cakrawala-0.1.0-windows-x64.zip` in PowerShell |
| Mac | `shasum -a 256 cakrawala-0.1.0-mac-arm64.zip` |
| Linux | `sha256sum cakrawala-0.1.0-linux-x64.tar.gz` |

## A newer version, or away with it

For a newer version, put the new folder in the place of the old one. Your projects and settings are elsewhere and stay.

To remove it, delete the folder, or the app on a Mac. Settings and the list of your projects are in `%LOCALAPPDATA%\cakrawala` on Windows, `~/Library/Application Support/cakrawala` on a Mac and `~/.local/share/cakrawala` on Linux. Python and the packages that steps use are in the folders of `uv`, which other programs may use too: `%LOCALAPPDATA%\uv` on Windows, else `~/.cache/uv` and `~/.local/share/uv`. Your projects stay until you delete them.
