# LocalSend

Send files between Breve and a phone, a tablet or another computer that has [LocalSend](https://localsend.org), a free
app for Android, iPhone, Windows, Mac and Linux. They go straight across your own network, encrypted, with no
account and nothing uploaded.

## Send

1. Open LocalSend on the other device, on the same network.
2. In Breve, right-click a chip on the [ledge](ledge.md), or a file or the stack in the [stash](stash.md), and pick
   *Send with LocalSend…*.
3. Pick the device, and accept the files there.

A folder is sent with everything in it. If the device asks for a PIN, type the one set in its LocalSend.
*Cancel*, Escape and closing the panel stop a transfer.

**A device doesn't show?** Its LocalSend has to be open, with *Encryption* on and the usual port (53317), as they are
unless changed. Breve looks at the 254 addresses around your own, so a device on another part of a large network, or
on a guest Wi-Fi that keeps devices apart, isn't found.

## Receive

1. Turn on *Receive files* in [settings](settings.md), under *General*. It is off to begin with.
2. On the other device, open LocalSend, pick the files and then this computer, which goes by its own name.
3. A panel in the corner says who wants to send what. *Accept* it.

The files are saved in your Downloads folder and put on the [ledge](ledge.md). Nothing comes in without your
*Accept*, and nothing you have is overwritten. A text sent from LocalSend comes as a text file.

**Windows asks about the firewall** the first time you turn it on. Allow Breve on private networks; that takes an
administrator. Without it, other devices can't reach Breve. On Linux, a firewall that is on has to let port 53317
(TCP and UDP) through.

**"LocalSend itself is open"** under the switch means it, or another app, is using the port, so files go there. Close it,
then switch *Receive files* off and on.
