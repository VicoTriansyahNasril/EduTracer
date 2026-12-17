import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:go_router/go_router.dart';

import '../features/auth/presentation/auth_cubit.dart';
import '../features/auth/presentation/login_page.dart';
import '../features/auth/presentation/school_picker_page.dart';
import '../features/auth/presentation/splash_page.dart';
import '../features/home/presentation/home_page.dart';

abstract final class Routes {
  static const splash = '/splash';
  static const login = '/login';
  static const pickSchool = '/pilih-sekolah';
  static const home = '/';
}

/// Where the app must be for [state]; null means [location] is fine.
String? redirectFor(AuthState state, String location) {
  final target = switch (state) {
    AuthUnknown() => Routes.splash,
    Unauthenticated() => Routes.login,
    SchoolSelectionRequired() => Routes.pickSchool,
    Authenticated() =>
      const {Routes.splash, Routes.login, Routes.pickSchool}.contains(location)
          ? Routes.home
          : null,
  };
  return target == location ? null : target;
}

GoRouter buildRouter(AuthCubit auth) => GoRouter(
  initialLocation: Routes.splash,
  refreshListenable: _StreamListenable(auth.stream),
  redirect: (context, state) => redirectFor(auth.state, state.matchedLocation),
  routes: [
    GoRoute(path: Routes.splash, builder: (_, _) => const SplashPage()),
    GoRoute(path: Routes.login, builder: (_, _) => const LoginPage()),
    GoRoute(
      path: Routes.pickSchool,
      builder: (_, _) => const SchoolPickerPage(),
    ),
    GoRoute(path: Routes.home, builder: (_, _) => const HomePage()),
  ],
);

class _StreamListenable extends ChangeNotifier {
  _StreamListenable(Stream<Object?> stream) {
    _sub = stream.listen((_) => notifyListeners());
  }

  late final StreamSubscription<Object?> _sub;

  @override
  void dispose() {
    _sub.cancel();
    super.dispose();
  }
}
