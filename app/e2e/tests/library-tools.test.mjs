// e2e: pin a playlist, add a song to another playlist, like and remove a song, and the Black theme.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ID, STATE_CHECKED, VK, regValue, until } from '../lib/app.mjs';
import { likedSongs } from '../lib/fake-spotify.mjs';
import { suite } from '../lib/suite.mjs';

const t = suite();
const names = async app => (await app.names()).filter(n => /^(Liked Songs|Playlist )/.test(n));

test('a pinned playlist stays under Liked Songs after a restart', async () => {
  t.fake.state.liked = likedSongs(1);
  let app = await t.start({ signedIn: true });
  await app.waitFor('Liked Songs, 1 song');
  await app.wheel(-3);
  await app.waitFor('Playlist 3, 5 songs');
  assert.equal(await app.control('Pin Liked Songs'), null, 'Liked Songs stays first without a pin');
  await app.press('Pin Playlist 3');
  await until(() => regValue('Pinned') === 'pl0002', 'the pin to be saved');
  await app.wheel(10);
  await until(async () => (await names(app))[1]?.startsWith('Playlist 3'), 'Playlist 3 under Liked Songs');

  app = await t.restart();
  await app.waitFor('Liked Songs, 1 song');
  const order = await names(app);
  assert.ok(order[0].startsWith('Liked Songs'), `Liked Songs stays first: ${order}`);
  assert.ok(order[1].startsWith('Playlist 3'), `the pin stays after a restart: ${order}`);
  await app.press('Unpin Playlist 3');
  await until(() => !regValue('Pinned'), 'the pin to be cleared');
});

test('plus on a song adds it to the playlist the user picks', async () => {
  const app = await t.start({ signedIn: true });
  await app.press('Playlist 1, 5 songs');
  await app.press('Add Song 1.1 to a playlist');
  await app.waitFor('Add to Playlist 3');
  await app.press('Add to Playlist 3');
  await until(() => t.fake.find('POST', '/v1/playlists/pl0002/items').length, 'Spotify to be asked to add the song');
  const body = JSON.parse(t.fake.find('POST', '/v1/playlists/pl0002/items').at(-1).body);
  assert.deepEqual(body, { uris: ['spotify:track:t0x0'] });
  assert.equal(t.fake.state.lib.tracks.pl0002.at(-1).uri, 'spotify:track:t0x0');
});

test('the heart likes the song playing, and remove takes a song off a playlist of yours', async () => {
  const app = await t.start({ signedIn: true });
  await until(() => t.fake.device, 'the player to register');
  await app.press('Playlist 1, 5 songs');
  await app.press('Song 1.1 by Artist 1');
  await app.waitFor('Song 1.1 by Artist 1, playing');
  await app.waitFor('Like');
  await app.press('Like');
  await until(() => t.fake.find('PUT', '/v1/me/library').length, 'Spotify to be asked to like the song');
  await app.waitFor('Unlike');
  assert.equal(t.fake.state.liked[0]?.uri, 'spotify:track:t0x0');

  await app.press('Remove Song 1.2');
  await until(() => t.fake.find('DELETE', '/v1/playlists/pl0000/items').length, 'Spotify to be asked to remove the song');
  await until(() => !t.fake.state.lib.tracks.pl0000.some(s => s.uri === 'spotify:track:t0x1'), 'the song to leave the playlist');
  assert.equal(await app.control('Song 1.2 by Artist 2'), null);
});

test('a new playlist can be made, renamed, and have its songs dragged', async () => {
  const app = await t.start({ signedIn: true });
  await app.press('New playlist');
  await app.waitFor('Playlist name');
  await app.type('Road');
  await app.key(VK.enter);
  await until(() => t.fake.find('POST', '/v1/me/playlists').length, 'Spotify to be asked to make the playlist');
  await until(async () => (await app.control('Road, 0 songs')) || (await app.wheel(-3), false), 'the new playlist');

  await app.press('Playlist 1, 5 songs');
  await app.press('Rename playlist');
  await app.waitFor('Playlist name');
  await app.type('Night');
  await app.key(VK.enter);
  await until(() => t.fake.find('PUT', '/v1/playlists/pl0000').length, 'Spotify to be asked to rename');
  await app.press(ID.back);
  await app.waitFor('Night, 5 songs');
  await app.press('Night, 5 songs');

  await app.waitFor('Song 1.1 by Artist 1');
  // Song rows start under the header: drag the first onto the third.
  await app.mouse([80, 77], [80, 120], [80, 165]);
  await until(() => t.fake.find('PUT', '/v1/playlists/pl0000/items').some(r => r.body.includes('range_start')), 'Spotify to be asked to reorder');
  await until(() => t.fake.state.lib.tracks.pl0000[0]?.name === 'Song 1.2', 'the first song to move down');
});

test('pinned playlists can be dragged into a saved order', async () => {
  t.fake.state.liked = likedSongs(1);
  const app = await t.start({ signedIn: true });
  await app.waitFor('Liked Songs, 1 song');
  await app.press('Pin Playlist 1');
  await app.wheel(-3);
  await app.press('Pin Playlist 3');
  await app.wheel(10);
  await until(() => regValue('Pinned') === 'pl0000,pl0002', 'both pins to be saved');
  await app.waitFor('Playlist 1, 5 songs');
  await app.waitFor('Playlist 3, 5 songs');
  // Playlist 3 is the second pin, after Recently played and Saved albums. Drag it onto Playlist 1.
  await app.mouse([80, 267], [80, 247], [80, 227]);
  await until(() => regValue('Pinned') === 'pl0002,pl0000', 'the pin order to change');
});

test('a heart on a song row likes that song', async () => {
  const app = await t.start({ signedIn: true });
  await app.press('Playlist 1, 5 songs');
  await app.waitFor('Like Song 1.1');
  await app.press('Like Song 1.1');
  await until(() => t.fake.find('PUT', '/v1/me/library').length, 'Spotify to be asked to like the song');
  await app.waitFor('Unlike Song 1.1');
  assert.equal(t.fake.state.liked[0]?.uri, 'spotify:track:t0x0');
});

test('clicking a song-row icon with the mouse uses the icon, not the song', async () => {
  const app = await t.start({ signedIn: true });
  await until(() => t.fake.device, 'the player to register');
  await app.press('Playlist 1, 5 songs');
  await app.waitFor('Like Song 1.1');
  // First song row sits under the header; icons from the right: remove, add, queue, heart.
  await app.mouse([194, 77]);
  await until(() => t.fake.find('PUT', '/v1/me/library').length, 'the heart click to like the song');
  await app.waitFor('Unlike Song 1.1');
  assert.equal(t.fake.playback, null, 'the click did not play the song');
  await app.mouse([222, 77]);
  await until(() => t.fake.find('POST', '/v1/me/player/queue').length, 'the queue click to add the song');
  assert.equal(t.fake.playback, null, 'the queue click did not play the song');
  await app.mouse([250, 77]);
  await app.waitFor('Add to Playlist 3');
  assert.equal(t.fake.playback, null, 'the add click did not play the song');
  await app.press(ID.back);
  await app.waitFor('Remove Song 1.1');
  await app.mouse([278, 77]);
  await until(() => t.fake.find('DELETE', '/v1/playlists/pl0000/items').length, 'the remove click to take the song off');
  assert.equal(t.fake.playback, null, 'the remove click did not play the song');
});

test('Recently played lists songs that were played', async () => {
  const app = await t.start({ signedIn: true });
  await until(() => t.fake.device, 'the player to register');
  await app.press('Playlist 1, 5 songs');
  await app.press('Song 1.1 by Artist 1');
  await app.waitFor('Song 1.1 by Artist 1, playing');
  await app.press(ID.back);
  await app.press('Recently played');
  await app.waitFor('Song 1.1 by Artist 1, playing');
  await app.press('Song 1.1 by Artist 1, playing');
  await until(() => t.fake.find('PUT', '/v1/me/player/play').some(r => r.body.includes('t0x0')), 'the recent song to play');
});

test('Black theme is saved and stays after a restart', async () => {
  let app = await t.start({ settings: { Theme: 2 } });
  await app.press(ID.settings);
  await app.press('Black theme');
  await until(() => regValue('Theme') === 3, 'Black to be saved');
  assert.equal(((await app.waitFor('Black theme')).state & STATE_CHECKED) !== 0, true);

  app = await t.restart();
  await app.press(ID.settings);
  assert.equal(((await app.waitFor('Black theme')).state & STATE_CHECKED) !== 0, true);
});
