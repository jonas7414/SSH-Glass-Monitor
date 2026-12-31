import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

const html = readFileSync(new URL('./SSH-Glass-Migrate.html', import.meta.url), 'utf8');
const source = html.match(/<script id="converter">([\s\S]*?)<\/script>/)[1];
const migrate = runInNewContext(source + '\nmigrate');
const oldId = 'io.github.oxide-hud';
const newId = JSON.parse(readFileSync(new URL('../overlay/plugin.json', import.meta.url))).id;
const profile = { hosts: { '主機': { mount: '/data', pollSeconds: 15 } }, opacity: 70,
                  stopped: { lab: true }, placements: [{ left: 7 }] };
const config = {
  version: 1,
  plugins: { [oldId]: { enabled: false, approvedCapabilities: ['ui.write'] } },
  storage: { [oldId]: { glassProfiles: profile, other: 1 }, unrelated: { token: 'unchanged' } },
};
const text = JSON.stringify(config, null, 2);
const migrated = migrate(text);
const output = JSON.parse(migrated);
assert.deepEqual(output.storage[newId], { glassProfiles: profile });
delete output.storage[newId];
assert.deepEqual(output, config);
assert.throws(() => migrate(migrated), /exists/);
assert.throws(() => migrate(text.replace('false', 'true')), /enabled/);
assert.throws(() => migrate(text.replace(oldId, newId).replace(oldId, newId)), /exists/);
assert.throws(() => migrate(text.replace('glassProfiles', 'anything')), /missing/);
assert.throws(() => migrate(text.replace('"version": 1', '"version": 2')), /invalid/);
assert.throws(() => migrate('{'));
assert.ok(migrate(text.replace('"unchanged"', '9007199254740999')).includes('9007199254740999'));
if (process.argv.includes('--fixture')) {
  // Exercise the same transformation on a disposable Windows test profile.
  const fixture = JSON.parse(readFileSync(0, 'utf8'));
  const converted = migrate(JSON.stringify(fixture));
  assert.deepEqual(JSON.parse(converted).storage[newId], fixture.storage[oldId]);
  process.stdout.write(converted);
}
