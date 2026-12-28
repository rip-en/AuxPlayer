# Aux

**Your Spotify playlists, liked songs and search, right on the Windows taskbar.**

[![Downloads](https://raw.githubusercontent.com/rip-en/AuxPlayer/badges/downloads.svg)](https://github.com/rip-en/AuxPlayer/releases)

This is a fork of [ahizechi/Aux](https://github.com/ahizechi/Aux). It keeps the original taskbar player and adds
playlist pins, creating and editing playlists, adding and liking songs, recently played, album and artist search,
a queue tab, control of other Windows players, a Black theme, song sorting, saved albums, and Spotify devices. Installed copies of this fork update from
[rip-en/AuxPlayer](https://github.com/rip-en/AuxPlayer), not from the original Aux releases.

Aux plays your Spotify playlists from a small player on the taskbar, so you don't need the Spotify app open. Pick a
playlist or search for a song, then play, pause, skip, seek, shuffle and repeat from the taskbar or the panel above it.
It uses Spotify's own web player, so it plays what your Premium account plays. Open Windows media players, such as
the Spotify app, a browser or VLC, show under **Other players** so you can control those from the taskbar too.

https://github.com/user-attachments/assets/764023ea-187c-4096-8c30-8e4a0e2446d8

<p>
  <img src="docs/images/flyout.png" height="265" alt="The Aux panel: Playlists and Queue tabs, Liked Songs, Recently played, Saved albums, and the playlists with a plus to make a playlist, pin buttons and song counts, and below them the current song with devices, like, add and volume, a progress bar, and shuffle, previous, pause, next and repeat buttons">
  <img src="docs/images/queue.png" height="265" alt="The Queue tab: the song playing under Now playing, then upcoming songs under Next up, each with a heart, and Playlists and Queue tabs above the list">
  <img src="docs/images/players.png" height="265" alt="Other players above the Spotify playlists: VLC and Opera GX listed under Other players, then Playlists with Liked Songs">
  <img src="docs/images/search.png" height="265" alt="Search in Aux: the box says neon hours, with a song from your own playlists listed first and songs from Spotify below, each with a heart, a queue button and an add button">
  <img src="docs/images/songs.png" height="265" alt="A playlist opened in Aux: sort, search, play and shuffle at the top, songs listed by title, artist and length, with a heart, queue, add and remove on each row, and one song playing">
  <img src="docs/images/sort.png" height="265" alt="The song sort menu: Custom order, Title, Artist, Album, Recently added, Release date, Duration, Compact and List">
  <img src="docs/images/album.png" height="265" alt="An album opened in Aux, with sort, save, play and shuffle at the top">
  <img src="docs/images/saved.png" height="265" alt="Saved albums in Aux, listing an album by its name and artist">
  <img src="docs/images/devices.png" height="265" alt="Spotify devices in Aux: This PC playing here, and Phone">
  <img src="docs/images/settings.png" height="265" alt="Aux settings: System, Light, Dark and Black theme, accent colour, tick boxes for Cover colour, Glass, Song title, Scroll titles, Startup and Media keys, Sort, and Version 0.9.1">
</p>
<p>
  <img src="docs/images/cover-colour.png" height="300" alt="Cover colour: the panel taking its colours from the cover of the song playing">
  <img src="docs/images/glass.png" height="300" alt="Glass: the panel as see-through glass over the desktop behind it, with the colours behind it blurred">
</p>
<p>
  <img src="docs/images/widget.png" height="47" alt="The Aux player on the taskbar: the song's cover, title and artist with a progress line, and previous, play and next buttons">
  <img src="docs/images/widget-scroll.png" height="47" alt="Scroll titles on: a long song name sliding across the taskbar player">
</p>

## What you need

- Windows 10 or 11.
- The **Microsoft Edge WebView2 Runtime**. Windows 11 already has it. On Windows 10, install it from Microsoft if Aux says it is missing.
- **Spotify Premium**, if you want Aux to play your playlists. Spotify's web player only plays for Premium accounts.
  Other Windows players can be controlled without signing in.
- A free **Spotify app** of your own, on the Personal tier, made on Spotify's developer site. Aux walks you through it the first time you
  sign in, and it takes a couple of minutes. [Why?](#why-do-i-need-my-own-spotify-app)

## Download

1. Download the `.exe` from the [latest release](https://github.com/rip-en/AuxPlayer/releases/latest).
2. Open it. If Windows shows **Windows protected your PC**, click **More info**, then **Run anyway**. Windows shows
   this for apps from small developers that haven't paid for a code-signing certificate.
3. Aux installs itself, adds itself to the Start menu and appears on the taskbar. You can delete the file you
   downloaded.

To quit, right-click Aux on the taskbar and choose **Quit Aux**. To start it again, search for **Aux** in the Start
menu.

## Setup

The first time, click **Sign in to Spotify** on the taskbar, then **Sign in**. A page opens in your browser and
takes you through these steps:

1. Open the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard) and log in with your Spotify
   Premium account. Accept the developer terms if Spotify asks.
2. Click **Create app** and fill it in:
   - **App name** and **App description:** anything you like, such as "Aux".
   - **Redirect URI:** `http://127.0.0.1:8989/login` (type it exactly, then click **Add**).
   - **Which API/SDKs are you planning to use?** Tick **Web API** and **Web Playback SDK**.
   - Agree to Spotify's terms and click **Save**.
3. On your new app's page, copy the **Client ID** and paste it into the page Aux opened, then click **Continue**.
4. Spotify asks whether Aux may use your account. Click **Agree**, and your playlists appear in Aux.

You only do this once. Aux remembers your Client ID and stays signed in.

**Letting someone else use Aux with your app:** in the dashboard, open your app, go to **User Management**, and add
their name and the email address of their Spotify account. Spotify allows only a few people per app (five when this
was written), and each of them needs Premium. Or they can make their own app the same way.

## How to use it

- **Open the panel:** click the player on the taskbar. If you can't see it, click the small arrow next to the clock
  and look for the Aux icon.
- **Queue:** the **Queue** tab, next to **Playlists**, lists the songs Spotify will play next. Click a song there to
  play it. On a song row, the queue button adds that song to the queue. Spotify's public API cannot reorder or remove
  queued songs, so those stay in the Spotify app.
- **Play a playlist:** click it to open it, then click the play or shuffle icon at the top, or click a song.
  Aux lists the songs of playlists you made and playlists you follow. A playlist Spotify owns can still be played or shuffled.
  The bars icon marks the playlist playing, and the back arrow takes you to your playlists.
- **Sort songs:** the sort icon on a playlist, Liked Songs, or an album opens Custom order, Title, Artist, Album, Recently added, Release date, and Duration, and Compact or List. Click the same sort again to reverse it. Playing a song then follows the order on screen. Dragging a song still changes a playlist you own only in Custom order.
- **Pin a playlist:** click the pin on a playlist to keep it at the top of the list, under Liked Songs. Drag a pinned
  playlist to change its place among the others. Pins and their order stay after Aux restarts.
- **Arrange playlists:** drag a playlist, or focus it and press Alt+Up or Alt+Down. Settings **Sort** keeps Spotify’s **Recent** order or your **Custom** order. A new playlist appears above a custom order until you move it.
- **Make or change a playlist:** **+** on the Playlists heading makes a private playlist. Click the name of a playlist
  you own to rename it. Drag a song in that playlist to change its order. Liked Songs stay in Spotify's order. At the end of a playlist you can unfollow it, or delete one you own after confirming.
- **Other players:** Windows media players that are open, such as the Spotify app, a browser or VLC, show under
  **Other players**, above your Spotify playlists. Click one to control it from the taskbar. Aux's own Spotify player
  is the dock at the bottom, not one of those rows. To go back to it, click **Aux** under Other players, or play a
  playlist.
- **Recently played:** under Liked Songs. It lists the songs Spotify played last. Click one to play it from that list. If you signed
  in before Aux had this, your browser asks once whether Aux may see them.
- **Saved albums:** under Recently played. Open one like an album from search. Save or unsave an album from its header, or from a heart on an album in search.
- **Search:** click the magnifying glass at the top of the panel, or just start typing. On your playlists it looks
  through the songs in Liked Songs, the playlists you made, and the playlists you follow, then songs, albums, artists, and playlists on Spotify. A song of
  yours plays from its playlist, which carries on after it; a song from Spotify plays from its album. Open an album
  to see its songs, or an artist to see their albums. A playlist or album in the results can be followed or saved. Inside a playlist it looks through just that playlist. Search
  finds songs by title or artist. If Spotify pauses library reading, Aux keeps the songs already loaded and says so.
- **Control playback:** the buttons along the bottom are shuffle, previous, play or pause, next and repeat. Click or
  drag the progress bar to jump, and click the speaker for the volume. The device button lists Spotify devices and moves playback to the one you pick. While Aux is playing, click the cover to open the album, or the artist line to open the artist.
- **Liked Songs:** they come first in the list, and play and shuffle like a playlist. If you signed in before Aux had
  them, open Liked Songs and click **Allow in browser** to see the songs. You can play them without that.
- **Add a song to a playlist:** click **+** on a song, or beside the speaker, then pick the playlist. When a playlist
  of yours ends, Spotify carries on with songs it picks; **+** beside the speaker still adds the one playing. If you
  signed in before Aux had this, your browser asks once whether Aux may change your playlists.
- **Like or remove a song:** the heart on the song playing, or on a song row, likes or unlikes that song. In a
  playlist of yours, remove takes that song off the playlist.
- **On the taskbar:** previous, play or pause and next work without opening the panel. With nothing playing, the
  play button starts the playlist you played last. Drag the player to move it along the taskbar, or onto another
  display's taskbar. For that, turn on **Show my taskbar on all displays** in Windows' Settings, under Personalisation,
  Taskbar, Taskbar behaviours. If that display is unplugged, the player waits on the main taskbar.
- **Keyboard:** your keyboard's media keys work while Aux is signed in, or while it is controlling another player. You can also pick keys of your own for play or
  pause, next, previous and the volume, in **Settings**, **Shortcuts**. In the panel, **Tab** moves between
  controls, **Enter** or **Space** presses one, the arrow keys move through lists and adjust the progress bar and
  volume, and **Esc** goes back or closes the panel. Screen readers can read the panel and the player on the taskbar.
- **Settings** (the sliders button at the top): choose System, Light, Dark or Black, and a colour, then tick or untick:
  - **Cover colour:** the panel takes its colours from the cover of the song playing, in place of the colour you chose.
  - **Glass:** the whole panel is a sheet of glass, with your desktop showing softly through it. To do this Aux takes a
    picture of the screen behind the panel as it opens. It is only ever in memory, and is gone when the panel closes.
  - **Song title:** show the song's title and artist on the taskbar. Untick it for just the cover and buttons.
  - **Scroll titles:** slide a song or artist name that does not fit on the taskbar. Off until you tick it. Names that fit stay still. When Windows animations are off, a long name ends in an ellipsis.
  - **Startup:** start Aux with Windows.
  - **Media keys:** let Aux take the keyboard's play, pause, next and previous keys.
  - **Sort:** **Recent** keeps Spotify’s playlist order. **Custom** keeps the order you drag.
  - **Uninstall:** asks you to confirm, then removes Aux from this PC.

## Updates

Aux updates itself. It checks for a new version every 10 minutes, installs it in the background and restarts when nothing
is playing. To check straight away, open **Settings** and click the version number.

## Privacy

Aux talks to Spotify, to Windows' own media controls for other players, and, to check for updates, to this repository
on GitHub. It doesn't collect anything about you.

- Your Spotify sign-in is kept by Windows in Credential Manager on your PC.
- Music plays through Spotify's own web player inside Aux, the same player as on open.spotify.com. Aux never sees
  or saves the audio.
- What you type in the search goes to Spotify, a moment after you stop typing. Aux forgets it, and the songs it found,
  when you leave the search or close the panel. Only album covers may stay in the web player's cache for a while.
- Your Client ID, volume and settings are kept in the Windows registry on your PC.
- When Spotify can't play a song, Aux notes when, which song, and any request that was refused in `playback.log` in
  `%LOCALAPPDATA%\AuxPlayer`. Aux doesn't send it anywhere, and signing out deletes it.

## Uninstall

Open **Settings** and click **Uninstall**, then **Confirm uninstall**. Aux removes the install folder, its data folder, the Start menu shortcut, the Startup entry, the sign-in in Credential Manager, and its settings.

If you won't use it again, delete your app in the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard).

## Questions and problems

### Why do I need my own Spotify app?

Spotify lets each developer app be used by only a handful of people unless Spotify approves it for wide use, which
it doesn't do for personal projects like this one. With your own app, Aux works for you no matter how many other
people use it.

### It says the page has expired, or nothing happens after I paste the Client ID

Click **Sign in** in Aux again to start over. Check that the redirect URI in your Spotify app is exactly
`http://127.0.0.1:8989/login` and that **Web API** and **Web Playback SDK** are ticked.

### Spotify says "INVALID_CLIENT" or that I'm not registered

The Client ID doesn't match your app, or you signed in with a Spotify account that isn't the app's owner or listed
under **User Management**.

### It says Spotify couldn't play a song

Spotify's own player reported the error, and usually goes on to the next song by itself. Try the same song at
[open.spotify.com](https://open.spotify.com) in Microsoft Edge. If it fails there too, the cause is Spotify, your
connection or your PC rather than Aux. If it plays there, [report it](https://github.com/rip-en/AuxPlayer/issues) with the
last lines of `playback.log`: press **Win + R** and paste `%LOCALAPPDATA%\AuxPlayer` to find it. The lines name the songs
that failed.

Something else not working? [Report it here](https://github.com/rip-en/AuxPlayer/issues). If you've found a
security problem, please follow [SECURITY.md](SECURITY.md) instead of posting it publicly.

Developers: see [building from source](docs/building.md) and [making a release](docs/releasing.md).

## Licence

Aux is free and open source under the [MIT licence](LICENSE). It uses the [Geist](https://vercel.com/font) font
under the [SIL Open Font License](app/assets/Geist-OFL.txt). Original Aux is by
[ahizechi](https://github.com/ahizechi/Aux). Other-player control and the black theme follow ideas from
[Aux-Universal](https://github.com/brunooyb/Aux-Universal).

Aux isn't made, endorsed or supported by Spotify. Spotify is a trademark of Spotify AB. It's for personal,
non-commercial use, under Spotify's [Developer Terms](https://developer.spotify.com/terms).
