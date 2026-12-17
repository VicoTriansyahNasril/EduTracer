Map<String, Object?> sessionJson({
  String id = 'sesi-1',
  String method = 'manual',
  String status = 'open',
  bool canManage = true,
}) => {
  'id': id,
  'class_subject_id': 'cs-1',
  'schedule_id': 'slot-1',
  'date': '2026-12-14',
  'method': method,
  'status': status,
  'opened_at': '2026-12-14T00:05:00Z',
  'late_after': '2026-12-14T00:20:00Z',
  'closed_at': status == 'closed' ? '2026-12-14T01:00:00Z' : null,
  'class': {'id': 'c-1', 'name': 'X-1'},
  'subject': {'id': 'sub-1', 'code': 'MTK', 'name': 'Matematika'},
  'teacher': {'id': 't-1', 'name': 'Rina'},
  'opened_by': {'id': 't-1', 'name': 'Rina'},
  'can_manage': canManage,
};

Map<String, Object?> recordJson(
  String student, {
  String status = 'present',
  String source = 'manual',
}) => {
  'id': 'rec-$student',
  'student_id': student,
  'status': status,
  'source': source,
  'recorded_at': '2026-12-14T00:10:00Z',
  'note': null,
};

Map<String, Object?> detailJson({
  Map<String, Object?>? session,
  Map<String, Object?>? sariRecord,
  Map<String, Object?>? tonoRecord,
}) => {
  'session': session ?? sessionJson(),
  'roster': [
    {
      'student': {'id': 'sari', 'name': 'Sari'},
      'record': sariRecord,
    },
    {
      'student': {'id': 'tono', 'name': 'Tono'},
      'record': tonoRecord,
    },
  ],
};
