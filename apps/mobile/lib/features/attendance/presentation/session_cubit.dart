import 'dart:async';

import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/realtime/realtime_client.dart';
import '../data/attendance_api.dart';
import '../data/attendance_models.dart';

sealed class SessionState extends Equatable {
  const SessionState();

  @override
  List<Object?> get props => [];
}

final class SessionLoading extends SessionState {
  const SessionLoading();
}

final class SessionFailed extends SessionState {
  const SessionFailed(this.failure);

  final AttendanceFailure failure;

  @override
  List<Object?> get props => [failure];
}

final class SessionLoaded extends SessionState {
  const SessionLoaded(
    this.detail, {
    this.edits = const {},
    this.busy = false,
    this.qr,
    this.error,
  });

  final SessionDetail detail;

  /// Unsaved status changes by student id.
  final Map<String, AttendanceStatus> edits;
  final bool busy;
  final QrToken? qr;

  /// Last failed action (shown once as a snackbar).
  final AttendanceFailure? error;

  /// Status shown for [entry]: an unsaved edit wins over the saved record.
  AttendanceStatus? statusOf(RosterEntry entry) =>
      edits[entry.student.id] ?? entry.record?.status;

  SessionLoaded copyWith({
    SessionDetail? detail,
    Map<String, AttendanceStatus>? edits,
    bool? busy,
    QrToken? qr,
    bool clearQr = false,
    AttendanceFailure? error,
  }) => SessionLoaded(
    detail ?? this.detail,
    edits: edits ?? this.edits,
    busy: busy ?? this.busy,
    qr: clearQr ? null : (qr ?? this.qr),
    error: error,
  );

  @override
  List<Object?> get props => [detail, edits, busy, qr, error];
}

/// One attendance session: roster edits, saving, closing, the rotating QR
/// token (for QR sessions) and live updates from [events].
class SessionCubit extends Cubit<SessionState> {
  SessionCubit(this._api, this.sessionId, {Stream<RealtimeEvent>? events})
    : super(const SessionLoading()) {
    _events = events?.listen(_onEvent);
  }

  final AttendanceApi _api;
  final String sessionId;
  StreamSubscription<RealtimeEvent>? _events;
  Timer? _qrTimer;

  Future<void> load() async {
    emit(const SessionLoading());
    try {
      _show(await _api.session(sessionId));
    } on AttendanceException catch (e) {
      emit(SessionFailed(e.failure));
    }
  }

  void setStatus(String studentId, AttendanceStatus status) {
    final s = state;
    if (s is! SessionLoaded || !s.detail.session.canManage) return;
    final saved = s.detail.roster
        .where((e) => e.student.id == studentId)
        .firstOrNull
        ?.record
        ?.status;
    final edits = Map.of(s.edits);
    if (saved == status) {
      edits.remove(studentId);
    } else {
      edits[studentId] = status;
    }
    emit(s.copyWith(edits: edits));
  }

  /// Marks every student without a status `present` (unsaved).
  void markUnrecordedPresent() {
    final s = state;
    if (s is! SessionLoaded || !s.detail.session.canManage) return;
    final edits = Map.of(s.edits);
    for (final e in s.detail.roster) {
      if (s.statusOf(e) == null) edits[e.student.id] = AttendanceStatus.present;
    }
    emit(s.copyWith(edits: edits));
  }

  /// Sends only the unsaved changes.
  Future<void> save() async {
    final s = state;
    if (s is! SessionLoaded || s.edits.isEmpty || s.busy) return;
    emit(s.copyWith(busy: true));
    try {
      final detail = await _api.saveRecords(sessionId, s.edits);
      emit(s.copyWith(detail: detail, edits: const {}, busy: false));
    } on AttendanceException catch (e) {
      emit(s.copyWith(busy: false, error: e.failure));
    }
  }

  /// Saves pending changes, then closes the session (unrecorded students
  /// become Alpa).
  Future<void> closeSession() async {
    var s = state;
    if (s is! SessionLoaded || s.busy) return;
    if (s.edits.isNotEmpty) {
      await save();
      s = state;
      if (s is! SessionLoaded || s.edits.isNotEmpty) return;
    }
    emit(s.copyWith(busy: true));
    try {
      final detail = await _api.close(sessionId);
      _qrTimer?.cancel();
      emit(
        s.copyWith(detail: detail, edits: const {}, busy: false, clearQr: true),
      );
    } on AttendanceException catch (e) {
      emit(s.copyWith(busy: false, error: e.failure));
    }
  }

  void _show(SessionDetail detail) {
    final previous = state;
    emit(
      SessionLoaded(
        detail,
        edits: previous is SessionLoaded ? previous.edits : const {},
      ),
    );
    final session = detail.session;
    if (session.method == AttendanceMethod.qr &&
        session.isOpen &&
        session.canManage) {
      _refreshQr();
    }
  }

  Future<void> _refreshQr() async {
    _qrTimer?.cancel();
    try {
      final qr = await _api.qrToken(sessionId);
      final s = state;
      if (isClosed || s is! SessionLoaded || !s.detail.session.isOpen) return;
      emit(s.copyWith(qr: qr));
      _qrTimer = Timer(qr.refreshAfter, _refreshQr);
    } on AttendanceException catch (e) {
      final s = state;
      if (isClosed || s is! SessionLoaded) return;
      if (e.failure == AttendanceFailure.closed) {
        emit(s.copyWith(clearQr: true));
      } else {
        _qrTimer = Timer(const Duration(seconds: 5), _refreshQr);
      }
    }
  }

  void _onEvent(RealtimeEvent event) {
    final s = state;
    if (event.type != RealtimeEvent.attendanceRecorded ||
        event.data['session_id'] != sessionId ||
        s is! SessionLoaded) {
      return;
    }
    final record = event.data['record'];
    if (record is! Map<String, Object?>) return;
    emit(
      s.copyWith(
        detail: s.detail.withRecord(AttendanceRecord.fromJson(record)),
      ),
    );
  }

  @override
  Future<void> close() async {
    _qrTimer?.cancel();
    await _events?.cancel();
    return super.close();
  }
}
