import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/ui/responsive.dart';
import '../../assignments/data/assignment_models.dart' show formatDateTime;
import '../../assignments/presentation/attachment_tile.dart';
import '../data/leave_api.dart';
import '../data/leave_models.dart';
import 'leave_widgets.dart';

/// One leave request; reviewers approve or reject it, the requester can
/// cancel it while pending.
class LeaveDetailPage extends StatefulWidget {
  const LeaveDetailPage({super.key, required this.id});

  final String id;

  @override
  State<LeaveDetailPage> createState() => _LeaveDetailPageState();
}

class _LeaveDetailPageState extends State<LeaveDetailPage> {
  LeaveRequestDetail? _detail;
  LeaveFailure? _failure;
  bool _busy = false;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    setState(() {
      _detail = null;
      _failure = null;
    });
    try {
      final d = await context.read<LeaveApi>().detail(widget.id);
      if (mounted) setState(() => _detail = d);
    } on LeaveException catch (e) {
      if (mounted) setState(() => _failure = e.failure);
    }
  }

  Future<void> _run(
    Future<LeaveRequestDetail> Function(LeaveApi) action,
    String done,
  ) async {
    final api = context.read<LeaveApi>();
    final messenger = ScaffoldMessenger.of(context);
    setState(() => _busy = true);
    try {
      final d = await action(api);
      if (!mounted) return;
      setState(() => _detail = d);
      messenger.showSnackBar(SnackBar(content: Text(done)));
    } on LeaveException catch (e) {
      messenger.showSnackBar(SnackBar(content: Text(leaveMessage(e.failure))));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _review(bool approve) async {
    final note = await showDialog<String>(
      context: context,
      builder: (_) => _ReviewDialog(approve: approve),
    );
    if (note == null || !mounted) return;
    await _run(
      (api) => api.review(widget.id, approve: approve, note: note),
      approve ? 'Surat izin disetujui.' : 'Surat izin ditolak.',
    );
  }

  Future<void> _cancel() async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Batalkan surat izin?'),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Tidak'),
          ),
          FilledButton(
            key: const Key('confirm-cancel'),
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Batalkan'),
          ),
        ],
      ),
    );
    if (!(ok ?? false) || !mounted) return;
    await _run((api) => api.cancel(widget.id), 'Surat izin dibatalkan.');
  }

  Widget? _actions(LeaveRequest r) {
    if (r.canReview) {
      return BottomActions(
        children: [
          OutlinedButton.icon(
            key: const Key('reject-leave'),
            onPressed: _busy ? null : () => _review(false),
            icon: const Icon(Icons.close),
            label: const Text('Tolak'),
          ),
          FilledButton.icon(
            key: const Key('approve-leave'),
            onPressed: _busy ? null : () => _review(true),
            icon: const Icon(Icons.check),
            label: const Text('Setujui'),
          ),
        ],
      );
    }
    if (r.canCancel) {
      return BottomActions(
        children: [
          OutlinedButton.icon(
            key: const Key('cancel-leave'),
            onPressed: _busy ? null : _cancel,
            icon: const Icon(Icons.cancel_outlined),
            label: const Text('Batalkan'),
          ),
        ],
      );
    }
    return null;
  }

  @override
  Widget build(BuildContext context) {
    final detail = _detail;
    return Scaffold(
      appBar: AppBar(title: const Text('Detail Surat Izin')),
      body: switch ((detail, _failure)) {
        (_, final failure?) => ResponsiveBody(
          child: LeaveErrorView(failure: failure, onRetry: _load),
        ),
        (null, _) => const Center(child: CircularProgressIndicator()),
        (final d?, _) => ResponsiveBody(bottom: false, child: _Body(detail: d)),
      },
      bottomNavigationBar: detail == null ? null : _actions(detail.request),
    );
  }
}

/// Asks for confirmation and an optional note; pops the note (may be
/// empty) or null when cancelled.
class _ReviewDialog extends StatefulWidget {
  const _ReviewDialog({required this.approve});

  final bool approve;

  @override
  State<_ReviewDialog> createState() => _ReviewDialogState();
}

class _ReviewDialogState extends State<_ReviewDialog> {
  final _note = TextEditingController();

  @override
  void dispose() {
    _note.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
    title: Text(widget.approve ? 'Setujui surat izin?' : 'Tolak surat izin?'),
    content: SingleChildScrollView(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (widget.approve)
            const Text(
              'Presensi alpa pada tanggal izin akan diubah menjadi sakit '
              'atau izin.',
            ),
          const SizedBox(height: 12),
          TextField(
            key: const Key('review-note'),
            controller: _note,
            maxLines: 3,
            maxLength: 2000,
            decoration: const InputDecoration(
              labelText: 'Catatan (opsional)',
              border: OutlineInputBorder(),
            ),
          ),
        ],
      ),
    ),
    actions: [
      TextButton(
        onPressed: () => Navigator.of(context).pop(),
        child: const Text('Batal'),
      ),
      FilledButton(
        key: const Key('confirm-review'),
        onPressed: () => Navigator.of(context).pop(_note.text),
        child: Text(widget.approve ? 'Setujui' : 'Tolak'),
      ),
    ],
  );
}

class _Body extends StatelessWidget {
  const _Body({required this.detail});

  final LeaveRequestDetail detail;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final r = detail.request;
    return ListView(
      padding: EdgeInsets.fromLTRB(
        16,
        16,
        16,
        16 + MediaQuery.paddingOf(context).bottom,
      ),
      children: [
        Wrap(
          spacing: 12,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            Text(r.studentName, style: theme.textTheme.titleLarge),
            LeaveStatusChip(status: r.status),
          ],
        ),
        if (r.className case final cls?) Text('Kelas $cls'),
        const SizedBox(height: 12),
        Text('${r.kind.label} · ${r.days} hari'),
        Text(r.range),
        if (r.requestedBy case final by?) ...[
          const SizedBox(height: 4),
          Text(
            'Diajukan oleh $by · ${formatDateTime(r.createdAt)}',
            style: theme.textTheme.bodySmall,
          ),
        ],
        const SizedBox(height: 16),
        Text('Alasan', style: theme.textTheme.titleMedium),
        const SizedBox(height: 4),
        SelectableText(r.reason),
        if (detail.attachments.isNotEmpty) ...[
          const SizedBox(height: 16),
          Text('Lampiran', style: theme.textTheme.titleMedium),
          for (final f in detail.attachments) AttachmentTile(attachment: f),
        ],
        if (r.reviewedAt case final at?) ...[
          const SizedBox(height: 16),
          Card(
            margin: EdgeInsets.zero,
            child: ListTile(
              leading: Icon(
                r.status == LeaveStatus.approved
                    ? Icons.check_circle_outline
                    : Icons.cancel_outlined,
              ),
              title: Text('${r.status.label} oleh ${r.reviewedBy ?? '-'}'),
              subtitle: Text([formatDateTime(at), ?r.reviewNote].join('\n')),
            ),
          ),
        ],
      ],
    );
  }
}
