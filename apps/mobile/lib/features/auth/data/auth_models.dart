import 'package:equatable/equatable.dart';

/// Role of a user inside one school. Wire values match the API (snake_case).
enum SchoolRole {
  schoolAdmin('school_admin'),
  teacher('teacher'),
  student('student'),
  parent('parent');

  const SchoolRole(this.wire);

  final String wire;

  /// Returns null for roles this app version does not know about.
  static SchoolRole? fromWire(String value) {
    for (final role in values) {
      if (role.wire == value) return role;
    }
    return null;
  }

  static List<SchoolRole> listFrom(Object? json) => [
    for (final v in (json as List<Object?>? ?? const []))
      if (v is String) ?fromWire(v),
  ];
}

class Membership extends Equatable {
  const Membership({
    required this.schoolId,
    required this.schoolName,
    required this.roles,
  });

  factory Membership.fromJson(Map<String, Object?> json) => Membership(
    schoolId: json['school_id']! as String,
    schoolName: json['school_name']! as String,
    roles: SchoolRole.listFrom(json['roles']),
  );

  final String schoolId;
  final String schoolName;
  final List<SchoolRole> roles;

  @override
  List<Object?> get props => [schoolId, schoolName, roles];
}

List<Membership> _memberships(Object? json) => [
  for (final m in (json as List<Object?>? ?? const []))
    Membership.fromJson(m! as Map<String, Object?>),
];

/// Tokens plus context returned by login, refresh and switch-school.
class Session extends Equatable {
  const Session({
    required this.accessToken,
    required this.refreshToken,
    required this.expiresIn,
    required this.activeSchoolId,
    required this.roles,
    required this.memberships,
  });

  factory Session.fromJson(Map<String, Object?> json) => Session(
    accessToken: json['access_token']! as String,
    refreshToken: json['refresh_token']! as String,
    expiresIn: (json['expires_in'] as num?)?.toInt() ?? 0,
    activeSchoolId: json['active_school_id'] as String?,
    roles: SchoolRole.listFrom(json['roles']),
    memberships: _memberships(json['memberships']),
  );

  final String accessToken;
  final String refreshToken;
  final int expiresIn;
  final String? activeSchoolId;
  final List<SchoolRole> roles;
  final List<Membership> memberships;

  @override
  List<Object?> get props => [
    accessToken,
    refreshToken,
    expiresIn,
    activeSchoolId,
    roles,
    memberships,
  ];
}

/// The signed-in user as returned by `GET /v1/me`.
class Me extends Equatable {
  const Me({
    required this.id,
    required this.name,
    required this.email,
    required this.phone,
    required this.activeSchoolId,
    required this.roles,
    required this.memberships,
  });

  factory Me.fromJson(Map<String, Object?> json) => Me(
    id: json['id']! as String,
    name: json['name']! as String,
    email: json['email']! as String,
    phone: json['phone'] as String?,
    activeSchoolId: json['active_school_id'] as String?,
    roles: SchoolRole.listFrom(json['roles']),
    memberships: _memberships(json['memberships']),
  );

  final String id;
  final String name;
  final String email;
  final String? phone;
  final String? activeSchoolId;
  final List<SchoolRole> roles;
  final List<Membership> memberships;

  Membership? get activeMembership {
    for (final m in memberships) {
      if (m.schoolId == activeSchoolId) return m;
    }
    return null;
  }

  @override
  List<Object?> get props => [
    id,
    name,
    email,
    phone,
    activeSchoolId,
    roles,
    memberships,
  ];
}

enum AuthFailure {
  invalidCredentials,
  accountDisabled,
  noActiveMembership,
  tooManyAttempts,

  /// Refresh token rejected: the user must sign in again.
  sessionInvalid,
  network,
  unknown,
}

class AuthException implements Exception {
  const AuthException(this.failure);

  final AuthFailure failure;

  @override
  String toString() => 'AuthException($failure)';
}
