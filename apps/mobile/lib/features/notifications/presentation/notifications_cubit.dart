import 'dart:async';

import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/realtime/realtime_client.dart';
import '../data/notification_models.dart';
import '../data/notifications_api.dart';

class NotificationsState extends Equatable {
  const NotificationsState({
    this.items = const [],
    this.unreadCount = 0,
    this.loading = false,
    this.failed = false,
  });

  final List<AppNotification> items;
  final int unreadCount;
  final bool loading;
  final bool failed;

  NotificationsState copyWith({
    List<AppNotification>? items,
    int? unreadCount,
    bool? loading,
    bool? failed,
  }) => NotificationsState(
    items: items ?? this.items,
    unreadCount: unreadCount ?? this.unreadCount,
    loading: loading ?? this.loading,
    failed: failed ?? this.failed,
  );

  @override
  List<Object?> get props => [items, unreadCount, loading, failed];
}

/// Notification history of the active school plus the unread badge; new
/// notifications arrive through [events].
class NotificationsCubit extends Cubit<NotificationsState> {
  NotificationsCubit(this._api, {Stream<RealtimeEvent>? events})
    : super(const NotificationsState()) {
    _events = events?.listen(_onEvent);
  }

  final NotificationsApi _api;
  StreamSubscription<RealtimeEvent>? _events;

  Future<void> load() async {
    emit(state.copyWith(loading: true, failed: false));
    try {
      final page = await _api.list();
      emit(
        NotificationsState(items: page.items, unreadCount: page.unreadCount),
      );
    } on NotificationsException {
      emit(state.copyWith(loading: false, failed: true));
    }
  }

  Future<void> markRead(AppNotification n) async {
    if (n.isRead) return;
    final now = DateTime.now();
    emit(
      state.copyWith(
        items: [
          for (final i in state.items) i.id == n.id ? i.markedRead(now) : i,
        ],
        unreadCount: (state.unreadCount - 1).clamp(0, 1 << 30),
      ),
    );
    try {
      await _api.markRead(n.id);
    } on NotificationsException {
      // The next load shows the server state again.
    }
  }

  Future<void> markAllRead() async {
    final now = DateTime.now();
    emit(
      state.copyWith(
        items: [for (final i in state.items) i.markedRead(now)],
        unreadCount: 0,
      ),
    );
    try {
      await _api.markAllRead();
    } on NotificationsException {
      // Ignored; see markRead.
    }
  }

  void _onEvent(RealtimeEvent event) {
    if (event.type != RealtimeEvent.notificationCreated) return;
    final n = AppNotification.fromJson(event.data);
    if (state.items.any((i) => i.id == n.id)) return;
    emit(
      state.copyWith(
        items: [n, ...state.items],
        unreadCount: state.unreadCount + (n.isRead ? 0 : 1),
      ),
    );
  }

  @override
  Future<void> close() async {
    await _events?.cancel();
    return super.close();
  }
}
