import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

const html = readFileSync(new URL('./SSH-Glass-Migrate.html', import.meta.url), 'utf8');
const source = html.match(/<script id="converter">([\s\S]*?)<\/script>/)[1];
const migrate = runInNewContext(source + '\nmigrate');
const oldId = 'io.github.oxide-hud';
const newId = JSON.parse(readFileSync(new URL('../overlay/plugin.json', import.meta.url))).id;
const profile = { hosts: { '主機': { host: 'localhost', port: 22, username: 'demo', mount: '/data', pollSeconds: 15 } }, opacity: 70,
                  stopped: { lab: true }, placements: [['[localhost]:22', 282, 7, 0]] };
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

function modified(change) {
  const data = structuredClone(config);
  change(data);
  return JSON.stringify(data);
}
for (const nested of [{storage:{}}, {preferences:{storage:{path:'/"\\'} }}]) {
  const input = modified(c => { c.storage.unrelated = nested; });
  const result = JSON.parse(migrate(input));
  assert.deepEqual(result.storage.unrelated, nested);
  assert.deepEqual(result.storage[newId], {glassProfiles:profile});
}
assert.deepEqual(JSON.parse(migrate(text.replace('"storage"', '"stor\\u0061ge"'))).storage[newId],
                 {glassProfiles: profile});
for (const bad of [
  c => c.plugins = [],
  c => c.settings = [],
  c => c.settings = {other: []},
  c => c.storage.unrelated = null,
  c => c.plugins.other = {enabled:'no'},
  c => c.plugins.other = {autoDisabled:0},
  c => c.plugins.other = {errorCount:-1},
  c => c.plugins.other = {errorCount:4294967296},
  c => c.plugins.other = {errorWindowStartedAtMs:'0'},
  c => c.plugins.other = {approvedCapabilities:[false]},
  c => c.plugins.other = {lastError:42},
  c => c.storage[oldId].glassProfiles.hosts.lab = null,
  c => c.storage[oldId].glassProfiles.stopped = [],
  c => c.storage[oldId].glassProfiles.placements = {},
]) assert.throws(() => migrate(modified(bad)), /invalid/);
const stamp = modified(c => c.plugins.other = {errorWindowStartedAtMs:123});
assert.ok(migrate(stamp.replace('123','18446744073709551615')).includes('18446744073709551615'));
assert.throws(() => migrate(stamp.replace('123','18446744073709551616')), /invalid/);
assert.throws(() => migrate(text.replace('"version": 1', '"version": 1.0')), /invalid/);
assert.throws(() => migrate(text.replace('"storage":', '"storage":{},"stor\\u0061ge":')), /invalid/);
const oldConsent = modified(c => {
  const prefs = c.storage[oldId].glassProfiles;
  prefs.autoDirect = true;
  prefs.hosts['主機'].allowDirect = true;
});
const fresh = JSON.parse(migrate(oldConsent));
assert.deepEqual(fresh.storage[newId].glassProfiles, profile);
assert.deepEqual(fresh.storage[oldId], JSON.parse(oldConsent).storage[oldId]);

for (const change of [
  p => p.hosts.lab = {},
  p => delete p.hosts['主機'].username,
  p => p.hosts['主機'].host = '-host',
  p => p.hosts['主機'].port = 65536,
  p => p.hosts['主機'].port = '22',
  p => p.hosts['主機'].mount = [],
  p => p.hosts['主機'].mount = '/' + '路'.repeat(80),
  p => p.hosts['主機'].mount = 'relative',
  p => p.hosts['主機'].pollSeconds = 12,
  p => p.placements = [['localhost', 999, 7, 0]],
]) assert.throws(() => migrate(modified(c => change(c.storage[oldId].glassProfiles))), /invalid/);
const full = structuredClone(config);
const bucket = full.storage[oldId];
bucket.glassProfiles.notes = '字💾';
const remaining = 256 * 1024 - Buffer.byteLength(JSON.stringify(bucket));
bucket.glassProfiles.notes += 'z'.repeat(remaining);
assert.ok(migrate(JSON.stringify(full)));
bucket.glassProfiles.notes += 'x';
assert.throws(() => migrate(JSON.stringify(full)), /oversize/);
