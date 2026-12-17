import 'package:edutracer/app/router.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/auth/presentation/auth_cubit.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  const me = Me(
    id: 'u1',
    name: 'Rina',
    email: 'rina@example.com',
    phone: null,
    activeSchoolId: 's1',
    roles: [SchoolRole.teacher],
    memberships: [],
  );

  test('unknown state waits on the splash screen', () {
    expect(redirectFor(const AuthUnknown(), '/'), '/splash');
    expect(redirectFor(const AuthUnknown(), '/splash'), isNull);
  });

  test('signed-out users always land on login', () {
    expect(redirectFor(const Unauthenticated(), '/'), '/login');
    expect(redirectFor(const Unauthenticated(), '/pilih-sekolah'), '/login');
    expect(redirectFor(const Unauthenticated(), '/login'), isNull);
  });

  test('school selection forces the picker', () {
    expect(
      redirectFor(const SchoolSelectionRequired([]), '/'),
      '/pilih-sekolah',
    );
    expect(
      redirectFor(const SchoolSelectionRequired([]), '/pilih-sekolah'),
      isNull,
    );
  });

  test('signed-in users leave the auth screens', () {
    expect(redirectFor(const Authenticated(me), '/login'), '/');
    expect(redirectFor(const Authenticated(me), '/splash'), '/');
    expect(redirectFor(const Authenticated(me), '/pilih-sekolah'), '/');
    expect(redirectFor(const Authenticated(me), '/'), isNull);
  });
}
