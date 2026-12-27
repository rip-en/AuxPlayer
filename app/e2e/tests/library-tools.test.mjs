// e2e: pin a playlist, add a song to another playlist, like and remove a song, and the Black theme.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ID, STATE_CHECKED, regValue, until } from '../lib/app.mjs';
import { likedSongs } from '../lib/fake-spotify.mjs';
import { suite } from '../lib/suite.mjs';

const t = suite();
const names = async app => (await app.names()).filter(n => /^(Liked Songs|Playlist )/.test(n));

test('a pinned playlist stays under Liked Songs after a restart', async () => {
  t.fake.state.liked = likedSongs(1);
  let app = await t.start({ signedIn: true });
  await app.waitFor('Liked Songs, 1 songs');
  await app.waitFor('Playlist 3, 5 songs');
  assert.equal(await app.control('Pin Liked Songs'), null, 'Liked Songs stays first without a pin');
  await app.press('Pin Playlist 3');
  await until(() => regValue('Pinned') === 'pl0002', 'the pin to be saved');
  await until(async () => (await names(app))[1]?.startsWith('Playlist 3'), 'Playlist 3 under Liked Songs');

  app = await t.restart();
  await app.waitFor('Liked Songs, 1 songs');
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
  await until(() => t.fake.find('PUT', '/v1/me/tracks').length, 'Spotify to be asked to like the song');
  await app.waitFor('Unlike');
  assert.equal(t.fake.state.liked[0]?.uri, 'spotify:track:t0x0');

  await app.press('Remove Song 1.2');
  await until(() => t.fake.find('DELETE', '/v1/playlists/pl0000/tracks').length, 'Spotify to be asked to remove the song');
  await until(() => !t.fake.state.lib.tracks.pl0000.some(s => s.uri === 'spotify:track:t0x1'), 'the song to leave the playlist');
  assert.equal(await app.control('Song 1.2 by Artist 2'), null);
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
