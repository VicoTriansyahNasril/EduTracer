import 'package:equatable/equatable.dart';

/// Who an announcement is for.
enum Audience {
  all('all', 'Semua'),
  parents('parents', 'Orang tua'),
  students('students', 'Siswa'),
  teachers('teachers', 'Guru');

  const Audience(this.wire, this.label);

  final String wire;
  final String label;

  static Audience fromWire(Object? value) =>
      values.firstWhere((a) => a.wire == value, orElse: () => Audience.all);
}

class AnnouncementSummary extends Equatable {
  const AnnouncementSummary({
    required this.id,
    required this.audience,
    required this.title,
    required this.excerpt,
    required this.publishedAt,
  });

  factory AnnouncementSummary.fromJson(Map<String, Object?> json) =>
      AnnouncementSummary(
        id: json['id']! as String,
        audience: Audience.fromWire(json['audience']),
        title: json['title']! as String,
        excerpt: json['excerpt'] as String? ?? '',
        publishedAt: DateTime.parse(json['published_at']! as String),
      );

  final String id;
  final Audience audience;
  final String title;
  final String excerpt;
  final DateTime publishedAt;

  @override
  List<Object?> get props => [id, title, publishedAt];
}

class Announcement extends Equatable {
  const Announcement({
    required this.id,
    required this.audience,
    required this.title,
    required this.body,
    required this.publishedAt,
    this.author,
  });

  factory Announcement.fromJson(Map<String, Object?> json) => Announcement(
    id: json['id']! as String,
    audience: Audience.fromWire(json['audience']),
    title: json['title']! as String,
    body: json['body']! as String,
    publishedAt: DateTime.parse(json['published_at']! as String),
    author: (json['author'] as Map<String, Object?>?)?['name'] as String?,
  );

  final String id;
  final Audience audience;
  final String title;
  final String body;
  final DateTime publishedAt;
  final String? author;

  @override
  List<Object?> get props => [id, title, body, publishedAt, author];
}

class AnnouncementPage {
  const AnnouncementPage(this.items, this.nextCursor);

  factory AnnouncementPage.fromJson(Map<String, Object?> json) =>
      AnnouncementPage([
        for (final i in json['items']! as List<Object?>)
          AnnouncementSummary.fromJson(i! as Map<String, Object?>),
      ], json['next_cursor'] as String?);

  final List<AnnouncementSummary> items;
  final String? nextCursor;
}
