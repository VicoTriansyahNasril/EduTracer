import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../data/auth_api.dart';
import '../data/auth_models.dart';
import '../data/token_store.dart';

sealed class AuthState extends Equatable {
  const AuthState();

  @override
  List<Object?> get props => [];
}

/// Stored tokens have not been checked yet (app start).
final class AuthUnknown extends AuthState {
  const AuthUnknown();
}

final class Unauthenticated extends AuthState {
  const Unauthenticated({
    this.sessionExpired = false,
    this.failure,
    this.submitting = false,
  });

  final bool sessionExpired;
  final AuthFailure? failure;
  final bool submitting;

  @override
  List<Object?> get props => [sessionExpired, failure, submitting];
}

final class SchoolSelectionRequired extends AuthState {
  const SchoolSelectionRequired(this.memberships);

  final List<Membership> memberships;

  @override
  List<Object?> get props => [memberships];
}

final class Authenticated extends AuthState {
  const Authenticated(this.me);

  final Me me;

  @override
  List<Object?> get props => [me];
}

class AuthCubit extends Cubit<AuthState> {
  AuthCubit(this._api, this._store) : super(const AuthUnknown());

  final AuthApi _api;
  final TokenStore _store;

  Future<void> restore() async {
    if (await _store.read() == null) {
      return emit(const Unauthenticated());
    }
    await _run(
      () async => _enter(await _authed((t) => _api.me(t.accessToken))),
    );
  }

  Future<void> login(String email, String password) async {
    emit(const Unauthenticated(submitting: true));
    await _run(() async {
      final session = await _api.login(email.trim().toLowerCase(), password);
      await _save(session);
      _enter(await _api.me(session.accessToken));
    });
  }

  Future<void> selectSchool(String schoolId) => _run(() async {
    final session = await _authed(
      (t) => _api.switchSchool(t.accessToken, schoolId, t.refreshToken),
    );
    await _save(session);
    _enter(await _api.me(session.accessToken));
  });

  /// Shows the school picker again (from the home menu).
  void changeSchool() {
    if (state case Authenticated(:final me) when me.memberships.length > 1) {
      emit(SchoolSelectionRequired(me.memberships));
    }
  }

  Future<void> logout() async {
    final tokens = await _store.read();
    if (tokens != null) {
      try {
        await _api.logout(tokens.refreshToken);
      } on AuthException {
        // Best effort: the local session ends regardless.
      }
    }
    await _store.clear();
    emit(const Unauthenticated());
  }

  /// Called by the HTTP layer when the refresh token was rejected.
  Future<void> sessionExpired() async {
    await _store.clear();
    emit(const Unauthenticated(sessionExpired: true));
  }

  void _enter(Me me) {
    if (me.activeSchoolId != null) return emit(Authenticated(me));
    if (me.memberships.isEmpty) {
      _store.clear();
      return emit(
        const Unauthenticated(failure: AuthFailure.noActiveMembership),
      );
    }
    emit(SchoolSelectionRequired(me.memberships));
  }

  Future<void> _save(Session s) =>
      _store.write(StoredTokens(s.accessToken, s.refreshToken));

  /// Runs [call] with the stored tokens, refreshing once if the access
  /// token is no longer accepted.
  Future<T> _authed<T>(Future<T> Function(StoredTokens tokens) call) async {
    final tokens = await _store.read();
    if (tokens == null) {
      throw const AuthException(AuthFailure.sessionInvalid);
    }
    try {
      return await call(tokens);
    } on AuthException catch (e) {
      if (e.failure != AuthFailure.sessionInvalid) rethrow;
      final session = await _api.refresh(tokens.refreshToken);
      await _save(session);
      return call(StoredTokens(session.accessToken, session.refreshToken));
    }
  }

  Future<void> _run(Future<void> Function() body) async {
    try {
      await body();
    } on AuthException catch (e) {
      if (e.failure == AuthFailure.sessionInvalid) {
        await sessionExpired();
      } else {
        emit(Unauthenticated(failure: e.failure));
      }
    }
  }
}
