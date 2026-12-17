import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../app/router.dart';
import '../../../core/ui/responsive.dart';
import '../../assignments/data/assignment_models.dart' show formatDateTime;
import '../../assignments/presentation/attachment_tile.dart' show BottomActions;
import '../data/grade_models.dart';
import '../data/grades_api.dart';
import 'grade_widgets.dart';

/// Loads a value once and on retry; shows progress and failures.
abstract class _LoaderState<W extends StatefulWidget, T> extends State<W> {
  T? value;
  GradeFailure? failure;

  Future<T> fetch(GradesApi api);

  @override
  void initState() {
    super.initState();
    _fetch();
  }

  Future<void> load() async {
    setState(() {
      value = null;
      failure = null;
    });
    await _fetch();
  }

  Future<void> _fetch() async {
    final api = context.read<GradesApi>();
    try {
      final v = await fetch(api);
      if (mounted) setState(() => value = v);
    } on GradeException catch (e) {
      if (mounted) setState(() => failure = e.failure);
    }
  }

  Widget body(T value);

  Widget content() {
    if (failure case final f?) {
      return GradeErrorView(failure: f, onRetry: load);
    }
    final v = value;
    if (v == null) return const Center(child: CircularProgressIndicator());
    return body(v);
  }
}

/// "Rapot": the student's (or a linked child's, [studentId]) published
/// report cards, newest term first.
class ReportCardsPage extends StatefulWidget {
  const ReportCardsPage({super.key, this.studentId});

  final String? studentId;

  @override
  State<ReportCardsPage> createState() => _ReportCardsPageState();
}

class _ReportCardsPageState
    extends _LoaderState<ReportCardsPage, List<ReportCard>> {
  @override
  Future<List<ReportCard>> fetch(GradesApi api) =>
      api.reportCards(studentId: widget.studentId);

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(
      title: Text(widget.studentId == null ? 'Rapot' : 'Rapot Anak'),
    ),
    body: ResponsiveBody(child: content()),
  );

  @override
  Widget body(List<ReportCard> cards) {
    if (cards.isEmpty) {
      return const MessageView(
        'Belum ada rapot yang diterbitkan. Rapot muncul di sini setelah '
        'sekolah menerbitkannya.',
      );
    }
    return RefreshIndicator(
      onRefresh: load,
      child: ListView.separated(
        key: const Key('report-cards'),
        itemCount: cards.length,
        separatorBuilder: (_, _) => const Divider(height: 1),
        itemBuilder: (context, i) {
          final c = cards[i];
          return ListTile(
            leading: const Icon(Icons.description_outlined),
            title: Text('${c.term.name} · Kelas ${c.className}'),
            subtitle: Text(
              [
                if (c.data?.average case final avg?)
                  'Rata-rata ${formatScore(avg)}',
                if (c.publishedAt case final at?)
                  'Terbit ${formatDateTime(at)}',
              ].join('\n'),
            ),
            isThreeLine: c.data?.average != null && c.publishedAt != null,
            onTap: () => context.push(Routes.reportCard(c.id)),
          );
        },
      ),
    );
  }
}

/// One report card: subjects, attendance and the homeroom note, with a PDF
/// download.
class ReportCardPage extends StatefulWidget {
  const ReportCardPage({super.key, required this.id});

  final String id;

  @override
  State<ReportCardPage> createState() => _ReportCardPageState();
}

class _ReportCardPageState extends _LoaderState<ReportCardPage, ReportCard> {
  bool _opening = false;

  @override
  Future<ReportCard> fetch(GradesApi api) => api.reportCard(widget.id);

  Future<void> _download() async {
    final api = context.read<GradesApi>();
    final messenger = ScaffoldMessenger.of(context);
    setState(() => _opening = true);
    try {
      await api.openReportCard(widget.id);
    } on GradeException catch (e) {
      messenger.showSnackBar(SnackBar(content: Text(gradeMessage(e.failure))));
    }
    if (mounted) setState(() => _opening = false);
  }

  @override
  Widget build(BuildContext context) {
    final card = value;
    return Scaffold(
      appBar: AppBar(title: const Text('Rapot')),
      body: ResponsiveBody(
        maxWidth: kWideContentWidth,
        bottom: card == null,
        child: content(),
      ),
      bottomNavigationBar: card == null
          ? null
          : BottomActions(
              children: [
                FilledButton.icon(
                  key: const Key('download-report-card'),
                  onPressed: _opening || !card.pdfReady ? null : _download,
                  icon: const Icon(Icons.download_outlined),
                  label: Text(
                    card.pdfReady ? 'Unduh PDF' : 'PDF sedang disiapkan',
                  ),
                ),
              ],
            ),
    );
  }

  @override
  Widget body(ReportCard card) {
    final theme = Theme.of(context);
    final data = card.data;
    return ListView(
      key: const Key('report-card'),
      padding: const EdgeInsets.all(16),
      children: [
        Text(
          data?.studentName ?? 'Rapot',
          style: theme.textTheme.headlineSmall,
        ),
        const SizedBox(height: 4),
        Text(
          [
            if (data != null) data.schoolName,
            'Kelas ${card.className} · ${card.term.name}',
            if (data != null) 'Tahun ajaran ${data.academicYear}',
            if (data?.homeroomTeacher case final t?) 'Wali kelas $t',
          ].join('\n'),
        ),
        const SizedBox(height: 12),
        AverageCard(label: 'Rata-rata', average: data?.average),
        const SizedBox(height: 12),
        if (data != null)
          AdaptiveGrid(
            children: [
              _Section(
                title: 'Nilai per mapel',
                children: [
                  if (data.subjects.isEmpty) const Text('Belum ada mapel.'),
                  for (final s in data.subjects)
                    _Row(
                      label: s.teacher == null
                          ? s.name
                          : '${s.name}\n${s.teacher}',
                      value: formatAverage(s.average),
                    ),
                ],
              ),
              _Section(
                title: 'Kehadiran',
                children: [
                  for (final (label, count) in data.attendance.rows)
                    _Row(label: label, value: '$count'),
                ],
              ),
              _Section(
                title: 'Catatan wali kelas',
                children: [Text(data.homeroomNote ?? '—')],
              ),
            ],
          ),
      ],
    );
  }
}

class _Section extends StatelessWidget {
  const _Section({required this.title, required this.children});

  final String title;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Card(
    margin: EdgeInsets.zero,
    child: Padding(
      padding: const EdgeInsets.all(16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(title, style: Theme.of(context).textTheme.titleMedium),
          const SizedBox(height: 8),
          ...children,
        ],
      ),
    ),
  );
}

class _Row extends StatelessWidget {
  const _Row({required this.label, required this.value});

  final String label;
  final String value;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(vertical: 4),
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Expanded(child: Text(label)),
        const SizedBox(width: 12),
        Text(value),
      ],
    ),
  );
}
