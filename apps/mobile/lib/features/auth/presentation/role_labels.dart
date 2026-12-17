import '../data/auth_models.dart';

extension SchoolRoleLabel on SchoolRole {
  String get label => switch (this) {
    SchoolRole.schoolAdmin => 'Admin Sekolah',
    SchoolRole.teacher => 'Guru',
    SchoolRole.student => 'Siswa',
    SchoolRole.parent => 'Orang Tua',
  };
}

/// Display order for roles; also which home a multi-role user sees first.
const rolePriority = [
  SchoolRole.teacher,
  SchoolRole.parent,
  SchoolRole.student,
  SchoolRole.schoolAdmin,
];

/// [roles] sorted by [rolePriority].
List<SchoolRole> byPriority(Iterable<SchoolRole> roles) => [
  for (final r in rolePriority)
    if (roles.contains(r)) r,
];
