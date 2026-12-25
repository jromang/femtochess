# Install on the CoreP4X

1. Open the **[web installer](https://jromang.github.io/femtochess/)** in Chrome or Edge on a computer.
   It shows the version and commit of the [latest stable release](https://github.com/jromang/femtochess/releases/latest).
2. Connect the CoreP4X’s **USB-C debug** port with a data cable. Select **Install FemtoChess**
   and choose the serial port. A fresh installation erases the board’s settings.
3. Prepare the microSD card in the PC's reader. Choose the engines, books and voices
   you want. If you have vintage ROMs you’re authorised to use, you can import them here.
4. Insert the card, plug the chessboard into the **USB-A host** port and power up.
   For later releases, **Settings › Updates** checks for signed firmware and card
   updates over Ethernet or Wi-Fi. You choose whether to install them.

**Upgrading from a development build older than 0.2.1?** Install once by USB to switch to
GitHub updates. From 0.2.1 onward, the board checks the signature and downloads the application
from GitHub Releases. Only the web installer uses the full flash image.

To build your own firmware, see the [build prerequisites](https://github.com/jromang/femtochess/blob/main/boards/corep4x/README.md#building)
and [local installer instructions](https://github.com/jromang/femtochess/blob/main/tools/installer/README.md#use-it).
