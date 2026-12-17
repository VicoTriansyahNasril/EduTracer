import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/schedule/data/schedule_models.dart';

Map<String, Object?> slotJson({
  String id = 'slot-1',
  int day = 1,
  String startsAt = '07:00:00',
  String endsAt = '08:30:00',
  String? room = 'R-101',
  String className = 'X-1',
  String subjectName = 'Matematika',
  String? teacherName = 'Rina',
}) => {
  'id': id,
  'day_of_week': day,
  'starts_at': startsAt,
  'ends_at': endsAt,
  'room': room,
  'class': {'id': 'class-$className', 'name': className},
  'subject': {'id': 'sub-$subjectName', 'code': 'MTK', 'name': subjectName},
  'teacher': teacherName == null
      ? null
      : {'id': 'user-$teacherName', 'name': teacherName},
};

Map<String, Object?> weeklyJson({
  String role = 'teacher',
  String? academicYearId = 'year-1',
  List<Map<String, Object?>> slots = const [],
}) => {'role': role, 'academic_year_id': academicYearId, 'slots': slots};

WeeklySchedule weekly(
  SchoolRole role, {
  String? academicYearId = 'year-1',
  List<Map<String, Object?>> slots = const [],
}) => WeeklySchedule.fromJson(
  weeklyJson(role: role.wire, academicYearId: academicYearId, slots: slots),
);
