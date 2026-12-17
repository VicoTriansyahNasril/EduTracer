import 'package:equatable/equatable.dart';

/// `attendance_records.status`; wire values match the API.
enum AttendanceStatus {
  present('present', 'Hadir'),
  late('late', 'Terlambat'),
  sick('sick', 'Sakit'),
  excused('excused', 'Izin'),
  absent('absent', 'Alpa');

  const AttendanceStatus(this.wire, this.label);

  final String wire;
  final String label;

  static AttendanceStatus? fromWire(Object? value) {
    for (final s in values) {
      if (s.wire == value) return s;
    }
    return null;
  }
}

enum AttendanceMethod {
  manual('manual', 'Manual'),
  qr('qr', 'QR');

  const AttendanceMethod(this.wire, this.label);

  final String wire;
  final String label;

  static AttendanceMethod fromWire(Object? value) =>
      value == 'qr' ? AttendanceMethod.qr : AttendanceMethod.manual;
}

/// Where a record came from: teacher, student scan, or marked on close.
enum RecordSource {
  manual('manual'),
  qr('qr'),
  system('system');

  const RecordSource(this.wire);

  final String wire;

  static RecordSource fromWire(Object? value) => switch (value) {
    'qr' => RecordSource.qr,
    'system' => RecordSource.system,
    _ => RecordSource.manual,
  };
}

class PersonRef extends Equatable {
  const PersonRef(this.id, this.name);

  static PersonRef? fromJson(Object? json) {
    if (json is! Map<String, Object?>) return null;
    return PersonRef(json['id']! as String, json['name']! as String);
  }

  final String id;
  final String name;

  @override
  List<Object?> get props => [id, name];
}

class AttendanceRecord extends Equatable {
  const AttendanceRecord({
    required this.id,
    required this.studentId,
    required this.status,
    required this.source,
    required this.recordedAt,
    this.note,
  });

  factory AttendanceRecord.fromJson(Map<String, Object?> json) =>
      AttendanceRecord(
        id: json['id']! as String,
        studentId: json['student_id']! as String,
        status:
            AttendanceStatus.fromWire(json['status']) ??
            AttendanceStatus.present,
        source: RecordSource.fromWire(json['source']),
        recordedAt: DateTime.parse(json['recorded_at']! as String),
        note: json['note'] as String?,
      );

  final String id;
  final String studentId;
  final AttendanceStatus status;
  final RecordSource source;
  final DateTime recordedAt;
  final String? note;

  @override
  List<Object?> get props => [id, studentId, status, source, recordedAt, note];
}

class AttendanceSession extends Equatable {
  const AttendanceSession({
    required this.id,
    required this.date,
    required this.method,
    required this.isOpen,
    required this.className,
    required this.subjectName,
    required this.canManage,
    this.teacherName,
    this.lateAfter,
  });

  factory AttendanceSession.fromJson(Map<String, Object?> json) {
    final cls = json['class']! as Map<String, Object?>;
    final subject = json['subject']! as Map<String, Object?>;
    return AttendanceSession(
      id: json['id']! as String,
      date: DateTime.parse(json['date']! as String),
      method: AttendanceMethod.fromWire(json['method']),
      isOpen: json['status'] == 'open',
      className: cls['name']! as String,
      subjectName: subject['name']! as String,
      canManage: json['can_manage'] == true,
      teacherName: PersonRef.fromJson(json['teacher'])?.name,
      lateAfter: switch (json['late_after']) {
        final String s => DateTime.parse(s),
        _ => null,
      },
    );
  }

  final String id;
  final DateTime date;
  final AttendanceMethod method;
  final bool isOpen;
  final String className;
  final String subjectName;
  final bool canManage;
  final String? teacherName;
  final DateTime? lateAfter;

  @override
  List<Object?> get props => [
    id,
    date,
    method,
    isOpen,
    className,
    subjectName,
    canManage,
    teacherName,
    lateAfter,
  ];
}

class RosterEntry extends Equatable {
  const RosterEntry(this.student, this.record);

  factory RosterEntry.fromJson(Map<String, Object?> json) => RosterEntry(
    PersonRef.fromJson(json['student'])!,
    switch (json['record']) {
      final Map<String, Object?> r => AttendanceRecord.fromJson(r),
      _ => null,
    },
  );

  final PersonRef student;
  final AttendanceRecord? record;

  RosterEntry withRecord(AttendanceRecord record) =>
      RosterEntry(student, record);

  @override
  List<Object?> get props => [student, record];
}

class SessionDetail extends Equatable {
  const SessionDetail(this.session, this.roster);

  factory SessionDetail.fromJson(Map<String, Object?> json) => SessionDetail(
    AttendanceSession.fromJson(json['session']! as Map<String, Object?>),
    [
      for (final e in (json['roster'] as List<Object?>? ?? const []))
        RosterEntry.fromJson(e! as Map<String, Object?>),
    ],
  );

  final AttendanceSession session;
  final List<RosterEntry> roster;

  /// The roster with [record] applied (e.g. from a realtime event).
  SessionDetail withRecord(AttendanceRecord record) => SessionDetail(session, [
    for (final e in roster)
      e.student.id == record.studentId ? e.withRecord(record) : e,
  ]);

  @override
  List<Object?> get props => [session, roster];
}

class QrToken extends Equatable {
  const QrToken(this.token, this.refreshAfter);

  factory QrToken.fromJson(Map<String, Object?> json) => QrToken(
    json['token']! as String,
    Duration(seconds: (json['refresh_after_secs'] as num? ?? 20).toInt()),
  );

  final String token;
  final Duration refreshAfter;

  @override
  List<Object?> get props => [token, refreshAfter];
}

class ScanResult extends Equatable {
  const ScanResult(this.created, this.record, this.session);

  factory ScanResult.fromJson(Map<String, Object?> json) => ScanResult(
    json['created'] == true,
    AttendanceRecord.fromJson(json['record']! as Map<String, Object?>),
    AttendanceSession.fromJson(json['session']! as Map<String, Object?>),
  );

  final bool created;
  final AttendanceRecord record;
  final AttendanceSession session;

  @override
  List<Object?> get props => [created, record, session];
}

class StatusCounts extends Equatable {
  const StatusCounts(this.byStatus, this.total);

  factory StatusCounts.fromJson(Map<String, Object?> json) => StatusCounts({
    for (final s in AttendanceStatus.values)
      s: (json[s.wire] as num? ?? 0).toInt(),
  }, (json['total'] as num? ?? 0).toInt());

  final Map<AttendanceStatus, int> byStatus;
  final int total;

  int operator [](AttendanceStatus status) => byStatus[status] ?? 0;

  @override
  List<Object?> get props => [byStatus, total];
}

class MyRecord extends Equatable {
  const MyRecord({
    required this.record,
    required this.date,
    required this.className,
    required this.subjectName,
  });

  factory MyRecord.fromJson(Map<String, Object?> json) => MyRecord(
    record: AttendanceRecord.fromJson(json['record']! as Map<String, Object?>),
    date: DateTime.parse(json['date']! as String),
    className: (json['class']! as Map<String, Object?>)['name']! as String,
    subjectName: (json['subject']! as Map<String, Object?>)['name']! as String,
  );

  final AttendanceRecord record;
  final DateTime date;
  final String className;
  final String subjectName;

  @override
  List<Object?> get props => [record, date, className, subjectName];
}

class MyRecordPage extends Equatable {
  const MyRecordPage(this.items, this.nextCursor);

  factory MyRecordPage.fromJson(Map<String, Object?> json) => MyRecordPage([
    for (final i in (json['items'] as List<Object?>? ?? const []))
      MyRecord.fromJson(i! as Map<String, Object?>),
  ], json['next_cursor'] as String?);

  final List<MyRecord> items;
  final String? nextCursor;

  @override
  List<Object?> get props => [items, nextCursor];
}

const _days = ['Senin', 'Selasa', 'Rabu', 'Kamis', 'Jumat', 'Sabtu', 'Minggu'];
const _months = [
  'Jan',
  'Feb',
  'Mar',
  'Apr',
  'Mei',
  'Jun',
  'Jul',
  'Agu',
  'Sep',
  'Okt',
  'Nov',
  'Des',
];

/// `Senin, 14 Des 2026`.
String formatDate(DateTime date) =>
    '${_days[date.weekday - 1]}, ${date.day} ${_months[date.month - 1]} ${date.year}';
