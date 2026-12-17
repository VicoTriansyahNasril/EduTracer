import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../app/router.dart';
import '../../../core/ui/responsive.dart';
import '../../assignments/data/assignment_models.dart' show formatDateTime;
import '../data/announcement_models.dart';
import '../data/announcements_api.dart';

/// "Pengumuman": the school's published announcements for the user,
/// newest first, loaded page by page.
class AnnouncementsPage extends StatefulWidget {
  const AnnouncementsPage({super.key});

  @override
  State<AnnouncementsPage> createState() => _AnnouncementsPageState();
}

class _AnnouncementsPageState extends State<AnnouncementsPage> {
  final List<AnnouncementSummary> _items = [];
  String? _cursor;
  bool _loading = true;
  bool _loadingMore = false;
  AnnouncementFailure? _failure;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    setState(() {
      _loading = true;
      _failure = null;
    });
    try {
      final page = await context.read<AnnouncementsApi>().list();
      if (!mounted) return;
      setState(() {
        _items
          ..clear()
          ..addAll(page.items);
        _cursor = page.nextCursor;
      });
    } on AnnouncementException catch (e) {
      if (mounted) setState(() => _failure = e.failure);
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _more() async {
    final cursor = _cursor;
    if (cursor == null || _loadingMore) return;
    setState(() => _loadingMore = true);
    try {
      final page = await context.read<AnnouncementsApi>().list(cursor: cursor);
      if (!mounted) return;
      setState(() {
        _items.addAll(page.items);
        _cursor = page.nextCursor;
      });
    } on AnnouncementException {
      // Retried on the next scroll.
    } finally {
      if (mounted) setState(() => _loadingMore = false);
    }
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text('Pengumuman')),
    body: ResponsiveBody(child: _content()),
  );

  Widget _content() {
    if (_loading) return const Center(child: CircularProgressIndicator());
    if (_failure case final failure?) {
      return Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(announcementMessage(failure), textAlign: TextAlign.center),
              const SizedBox(height: 12),
              OutlinedButton(onPressed: _load, child: const Text('Coba lagi')),
            ],
          ),
        ),
      );
    }
    if (_items.isEmpty) {
      return const Center(
        child: SingleChildScrollView(
          padding: EdgeInsets.all(24),
          child: Text('Belum ada pengumuman.', textAlign: TextAlign.center),
        ),
      );
    }
    return RefreshIndicator(
      onRefresh: _load,
      child: NotificationListener<ScrollNotification>(
        onNotification: (n) {
          if (n.metrics.extentAfter < 200) _more();
          return false;
        },
        child: ListView.separated(
          key: const Key('announcements'),
          itemCount: _items.length + (_loadingMore ? 1 : 0),
          separatorBuilder: (_, _) => const Divider(height: 1),
          itemBuilder: (context, i) {
            if (i == _items.length) {
              return const Padding(
                padding: EdgeInsets.all(16),
                child: Center(child: CircularProgressIndicator()),
              );
            }
            final a = _items[i];
            return ListTile(
              leading: const Icon(Icons.campaign_outlined),
              title: Text(
                a.title,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
              ),
              subtitle: Text(
                '${formatDateTime(a.publishedAt)}\n${a.excerpt}',
                maxLines: 4,
                overflow: TextOverflow.ellipsis,
              ),
              isThreeLine: true,
              onTap: () => context.push(Routes.announcement(a.id)),
            );
          },
        ),
      ),
    );
  }
}

/// One announcement.
class AnnouncementDetailPage extends StatefulWidget {
  const AnnouncementDetailPage({super.key, required this.id});

  final String id;

  @override
  State<AnnouncementDetailPage> createState() => _AnnouncementDetailPageState();
}

class _AnnouncementDetailPageState extends State<AnnouncementDetailPage> {
  Announcement? _value;
  AnnouncementFailure? _failure;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    setState(() => _failure = null);
    try {
      final a = await context.read<AnnouncementsApi>().detail(widget.id);
      if (mounted) setState(() => _value = a);
    } on AnnouncementException catch (e) {
      if (mounted) setState(() => _failure = e.failure);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final a = _value;
    return Scaffold(
      appBar: AppBar(title: const Text('Pengumuman')),
      body: ResponsiveBody(
        child: switch ((a, _failure)) {
          (_, final failure?) => Center(
            child: SingleChildScrollView(
              padding: const EdgeInsets.all(24),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(
                    announcementMessage(failure),
                    textAlign: TextAlign.center,
                  ),
                  const SizedBox(height: 12),
                  OutlinedButton(
                    onPressed: _load,
                    child: const Text('Coba lagi'),
                  ),
                ],
              ),
            ),
          ),
          (null, _) => const Center(child: CircularProgressIndicator()),
          (final a?, _) => ListView(
            padding: const EdgeInsets.all(16),
            children: [
              Text(a.title, style: theme.textTheme.titleLarge),
              const SizedBox(height: 4),
              Text(
                [
                  formatDateTime(a.publishedAt),
                  'Untuk: ${a.audience.label}',
                  ?a.author,
                ].join(' · '),
                style: theme.textTheme.bodySmall,
              ),
              const SizedBox(height: 16),
              SelectableText(a.body),
            ],
          ),
        },
      ),
    );
  }
}
