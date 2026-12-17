// k6 scenario "pagi": the morning attendance peak of one school.
//
// 30 teachers open today's session and save the roster while 300 students
// read their schedule/attendance and 300 parents read a child's data,
// ramping over 2 minutes. Dataset: `php artisan edutracer:seed-load`.
//
// Run with `just load-test` (Docker image grafana/k6). Environment:
//   BASE_URL  API base URL (default http://host.docker.internal:8100)
//   SLUG      seeded school slug (default uji-beban)
//   PASSWORD  password given to the seeder (required)
//   CLASSES / STUDENTS  must match the seeder (defaults 30 / 10)
// Never point this at production.

import http from 'k6/http';
import { check, fail, sleep } from 'k6';

const BASE = __ENV.BASE_URL || 'http://host.docker.internal:8100';
const SLUG = __ENV.SLUG || 'uji-beban';
const PASSWORD = __ENV.PASSWORD;
const CLASSES = Number(__ENV.CLASSES || 30);
const STUDENTS = CLASSES * Number(__ENV.STUDENTS || 10);

const ramp = (target) => ({
  executor: 'ramping-vus',
  startVUs: 0,
  stages: [
    { duration: '30s', target },
    { duration: __ENV.HOLD || '1m', target },
    { duration: '30s', target: 0 },
  ],
  gracefulRampDown: '10s',
});

export const options = {
  setupTimeout: '5m',
  scenarios: {
    teachers: { ...ramp(CLASSES), exec: 'teacher' },
    students: { ...ramp(STUDENTS), exec: 'student' },
    parents: { ...ramp(STUDENTS), exec: 'parent' },
  },
  thresholds: {
    'http_req_duration{kind:read}': ['p(95)<300'],
    'http_req_duration{kind:write}': ['p(95)<500'],
    http_req_failed: ['rate<0.01'],
  },
};

const json = { 'Content-Type': 'application/json' };

/** Request params; `name` groups URLs with ids into one metric series. */
function auth(token, kind, name) {
  const tags = name ? { kind, name } : { kind };
  return { headers: { ...json, Authorization: `Bearer ${token}` }, tags };
}

/** Logs every seeded account in (in batches) and returns their tokens. */
export function setup() {
  if (!PASSWORD) fail('PASSWORD is required');
  const login = (prefix, count) => {
    const tokens = [];
    for (let start = 1; start <= count; start += 25) {
      const batch = [];
      for (let n = start; n < Math.min(start + 25, count + 1); n++) {
        batch.push({
          method: 'POST',
          url: `${BASE}/v1/auth/login`,
          body: JSON.stringify({ email: `${prefix}${n}@${SLUG}.test`, password: PASSWORD }),
          params: { headers: json, tags: { kind: 'login' } },
        });
      }
      for (const res of http.batch(batch)) {
        if (res.status !== 200) fail(`login failed: ${res.status} ${res.body}`);
        tokens.push(res.json('access_token'));
      }
    }
    return tokens;
  };
  return {
    teachers: login('guru', CLASSES),
    students: login('siswa', STUDENTS),
    parents: login('ortu', STUDENTS),
  };
}

const pick = (tokens) => tokens[(__VU - 1) % tokens.length];

export function teacher(data) {
  const token = pick(data.teachers);
  const schedule = http.get(`${BASE}/v1/schedule`, auth(token, 'read'));
  check(schedule, { 'schedule 200': (r) => r.status === 200 });
  const slot = schedule.json('slots.0');
  if (!slot) return;
  const opened = http.post(
    `${BASE}/v1/attendance/sessions`,
    JSON.stringify({ class_subject_id: slot.class_subject_id, schedule_id: slot.id, method: 'manual' }),
    auth(token, 'write'),
  );
  check(opened, { 'session opened': (r) => r.status === 200 || r.status === 201 });
  const session = opened.json('session');
  if (!session || session.status !== 'open') {
    sleep(5);
    return;
  }
  const records = opened.json('roster').map((s, i) => ({
    student_id: s.student.id,
    status: i % 10 === 0 ? 'late' : 'present',
  }));
  const saved = http.put(
    `${BASE}/v1/attendance/sessions/${session.id}/records`,
    JSON.stringify({ records }),
    auth(token, 'write', '/v1/attendance/sessions/{id}/records'),
  );
  check(saved, { 'records saved': (r) => r.status === 200 });
  sleep(5 + Math.random() * 5);
}

export function student(data) {
  const token = pick(data.students);
  for (const path of ['/v1/schedule', '/v1/attendance/me/records?limit=20', '/v1/notifications?limit=20']) {
    check(http.get(`${BASE}${path}`, auth(token, 'read')), { [`${path} 200`]: (r) => r.status === 200 });
  }
  sleep(3 + Math.random() * 3);
}

export function parent(data) {
  const token = pick(data.parents);
  const children = http.get(`${BASE}/v1/me/children`, auth(token, 'read'));
  check(children, { 'children 200': (r) => r.status === 200 });
  const child = children.json('0.id');
  if (child) {
    for (const path of ['/v1/schedule', '/v1/attendance/me/recap']) {
      const res = http.get(`${BASE}${path}?student_id=${child}`, auth(token, 'read', `${path}?student_id`));
      check(res, { [`child ${path} 200`]: (r) => r.status === 200 });
    }
  }
  sleep(3 + Math.random() * 3);
}
