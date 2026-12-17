import 'package:equatable/equatable.dart';

class AppNotification extends Equatable {
  const AppNotification({
    required this.id,
    required this.kind,
    required this.title,
    required this.body,
    required this.createdAt,
    this.readAt,
    this.data = const {},
  });

  factory AppNotification.fromJson(Map<String, Object?> json) =>
      AppNotification(
        id: json['id']! as String,
        kind: json['kind']! as String,
        title: json['title']! as String,
        body: json['body']! as String,
        createdAt: DateTime.parse(json['created_at']! as String),
        readAt: switch (json['read_at']) {
          final String s => DateTime.parse(s),
          _ => null,
        },
        data: json['data'] as Map<String, Object?>? ?? const {},
      );

  final String id;
  final String kind;
  final String title;
  final String body;
  final DateTime createdAt;
  final DateTime? readAt;
  final Map<String, Object?> data;

  bool get isRead => readAt != null;

  AppNotification markedRead(DateTime at) => AppNotification(
    id: id,
    kind: kind,
    title: title,
    body: body,
    createdAt: createdAt,
    readAt: readAt ?? at,
    data: data,
  );

  @override
  List<Object?> get props => [id, kind, title, body, createdAt, readAt, data];
}

class NotificationPage extends Equatable {
  const NotificationPage(this.items, this.nextCursor, this.unreadCount);

  factory NotificationPage.fromJson(Map<String, Object?> json) =>
      NotificationPage(
        [
          for (final i in (json['items'] as List<Object?>? ?? const []))
            AppNotification.fromJson(i! as Map<String, Object?>),
        ],
        json['next_cursor'] as String?,
        (json['unread_count'] as num? ?? 0).toInt(),
      );

  final List<AppNotification> items;
  final String? nextCursor;
  final int unreadCount;

  @override
  List<Object?> get props => [items, nextCursor, unreadCount];
}
