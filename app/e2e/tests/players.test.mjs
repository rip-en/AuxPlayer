// e2e: pick the stand-in Windows player, the dock follows it, then Aux takes the dock back.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ID } from '../lib/app.mjs';
import { suite } from '../lib/suite.mjs';

const t = suite();
const row = 'Silent SMTC Check, Windows Media Player · Test';

test('picking another player moves the dock, and Aux takes it back', async () => {
  const app = await t.start({ signedIn: true, env: { AUX_FAKE_PLAYERS: '1' } });
  await app.waitFor(row);
  await app.press(row);
  await app.waitFor(`${row}, playing`);
  await app.waitFor('Aux, your Spotify playlists');
  await app.waitName(ID.toggle, 'Pause');
  await app.press(ID.toggle);
  await app.waitName(ID.toggle, 'Play');

  await app.press('Aux, your Spotify playlists');
  assert.equal(await app.control('Aux, your Spotify playlists'), null, 'the Aux row goes once the dock is back');
  await app.waitFor('Playlist 1, 5 songs');
});
