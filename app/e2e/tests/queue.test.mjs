// e2e: the Queue tab lists upcoming songs, a song can be added to the queue, and a queued song can be played.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ID, until } from '../lib/app.mjs';
import { suite } from '../lib/suite.mjs';

const t = suite();

test('the Queue tab shows upcoming songs, and add-to-queue puts a song there', async () => {
  const app = await t.start({ signedIn: true });
  await until(() => t.fake.device, 'the player to register');
  await app.press('Playlist 1, 5 songs');
  await app.press('Song 1.1 by Artist 1');
  await app.waitFor('Song 1.1 by Artist 1, playing');
  await app.press(ID.back);
  await app.press('Queue');
  await app.waitFor('Song 1.2 by Artist 2');
  await app.press('Playlists');
  await app.press('Playlist 3, 5 songs');
  await app.press('Add Song 3.1 to queue');
  await until(() => t.fake.find('POST', '/v1/me/player/queue').length, 'Spotify to be asked to queue the song');
  assert.equal(t.fake.find('POST', '/v1/me/player/queue').at(-1).query.uri, 'spotify:track:t2x0');
  await app.press(ID.back);
  await app.press('Queue');
  await app.waitFor('Song 3.1 by Artist 1');
  await app.press('Song 3.1 by Artist 1');
  await until(() => t.fake.find('PUT', '/v1/me/player/play').some(r => (r.body || '').includes('spotify:track:t2x0')), 'Spotify to play the queued song');
  await app.waitName(ID.toggle, 'Pause');
});
