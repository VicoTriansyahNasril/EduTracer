import 'package:equatable/equatable.dart';

import '../../auth/data/auth_models.dart';

/// ISO weekday as stored in `schedules.day_of_week` (1 = Senin … 7 = Minggu).
enum Weekday {
  monday(1, 'Senin'),
  tuesday(2, 'Selasa'),
  wednesday(3, 'Rabu'),
  thursday(4, 'Kamis'),
  friday(5, 'Jumat'),
  saturday(6, 'Sabtu'),
  sunday(7, 'Minggu');

  const Weekday(this.iso, this.label);

  final int iso;
  final String label;

  static Weekday fromIso(int iso) => values[(iso - 1).clamp(0, 6)];

  /// Dart's [DateTime.weekday] is ISO as well.
  static Weekday of(DateTime date) => fromIso(date.weekday);
}

/// A weekly slot. Times are wall-clock times of the school (`HH:MM:SS`).
class ScheduleSlot extends Equatable {
  const ScheduleSlot({
    required this.id,
    this.classSubjectId,
    required this.day,
    required this.startsAt,
    required this.endsAt,
    required this.room,
    required this.classId,
    required this.className,
    required this.subjectCode,
    required this.subjectName,
    required this.teacherName,
  });

  factory ScheduleSlot.fromJson(Map<String, Object?> json) {
    final cls = json['class']! as Map<String, Object?>;
    final subject = json['subject']! as Map<String, Object?>;
    final teacher = json['teacher'] as Map<String, Object?>?;
    return ScheduleSlot(
      id: json['id']! as String,
      classSubjectId: json['class_subject_id'] as String?,
      day: Weekday.fromIso((json['day_of_week']! as num).toInt()),
      startsAt: json['starts_at']! as String,
      endsAt: json['ends_at']! as String,
      room: json['room'] as String?,
      classId: cls['id']! as String,
      className: cls['name']! as String,
      subjectCode: subject['code']! as String,
      subjectName: subject['name']! as String,
      teacherName: teacher?['name'] as String?,
    );
  }

  final String id;

  /// Teaching assignment; needed to open an attendance session. Null from
  /// API versions before M3.
  final String? classSubjectId;
  final Weekday day;
  final String startsAt;
  final String endsAt;
  final String? room;
  final String classId;
  final String className;
  final String subjectCode;
  final String subjectName;
  final String? teacherName;

  /// `07:00–08:30`.
  String get timeRange => '${_hhmm(startsAt)}–${_hhmm(endsAt)}';

  static String _hhmm(String time) =>
      time.length >= 5 ? time.substring(0, 5) : time;

  @override
  List<Object?> get props => [
    id,
    classSubjectId,
    day,
    startsAt,
    endsAt,
    room,
    classId,
    className,
    subjectCode,
    subjectName,
    teacherName,
  ];
}

/// `GET /v1/schedule`: one role's slots in the active academic year.
class WeeklySchedule extends Equatable {
  const WeeklySchedule({
    required this.role,
    required this.academicYearId,
    required this.slots,
  });

  factory WeeklySchedule.fromJson(Map<String, Object?> json) => WeeklySchedule(
    role: SchoolRole.fromWire(json['role']! as String) ?? SchoolRole.student,
    academicYearId: json['academic_year_id'] as String?,
    slots: [
      for (final s in (json['slots'] as List<Object?>? ?? const []))
        ScheduleSlot.fromJson(s! as Map<String, Object?>),
    ],
  );

  final SchoolRole role;
  final String? academicYearId;

  /// Ordered by day, then start time (as returned by the API).
  final List<ScheduleSlot> slots;

  bool get hasActiveYear => academicYearId != null;

  List<ScheduleSlot> slotsFor(Weekday day) => [
    for (final s in slots)
      if (s.day == day) s,
  ];

  @override
  List<Object?> get props => [role, academicYearId, slots];
}
