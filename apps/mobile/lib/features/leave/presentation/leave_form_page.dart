import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/ui/responsive.dart';
import '../../assignments/data/assignment_models.dart';
import '../../assignments/presentation/attachment_tile.dart';
import '../data/leave_api.dart';
import '../data/leave_models.dart';

/// Most attachments on one leave request (API limit).
const kMaxLeaveAttachments = 5;

/// "Ajukan Izin": kind, date range, reason and up to five files (e.g. a
/// doctor's note). For a child with [studentId] (parents). Pops `true`.
class LeaveFormPage extends StatefulWidget {
  const LeaveFormPage({super.key, this.studentId, this.today});

  final String? studentId;

  /// Defaults to the current day; injectable for tests.
  final DateTime? today;

  @override
  State<LeaveFormPage> createState() => _LeaveFormPageState();
}

class _LeaveFormPageState extends State<LeaveFormPage> {
  final _reason = TextEditingController();
  LeaveKind _kind = LeaveKind.sick;
  late DateTime _start;
  late DateTime _end;
  final List<Attachment> _files = [];
  bool _busy = false;

  DateTime get _today {
    final now = widget.today ?? DateTime.now();
    return DateTime(now.year, now.month, now.day);
  }

  @override
  void initState() {
    super.initState();
    _start = _today;
    _end = _today;
  }

  @override
  void dispose() {
    _reason.dispose();
    super.dispose();
  }

  Future<void> _pickRange() async {
    final range = await showDateRangePicker(
      context: context,
      firstDate: _today.subtract(const Duration(days: 30)),
      lastDate: _today.add(const Duration(days: 365)),
      initialDateRange: DateTimeRange(start: _start, end: _end),
      helpText: 'Tanggal izin',
    );
    if (range != null) {
      setState(() {
        _start = range.start;
        _end = range.end;
      });
    }
  }

  Future<void> _submit() async {
    if (_reason.text.trim().isEmpty) {
      ScaffoldMessenger.of(context)
          .showSnackBar(const SnackBar(content: Text('Isi alasan izin.')));
      return;
    }
    setState(() => _busy = true);
    try {
      await context.read<LeaveApi>().create(
        LeaveDraft(
          studentId: widget.studentId,
          kind: _kind,
          startsOn: _start,
          endsOn: _end,
          reason: _reason.text,
          attachmentIds: [for (final f in _files) f.id],
        ),
      );
      if (!mounted) return;
      ScaffoldMessenger.of(context)
          .showSnackBar(const SnackBar(content: Text('Surat izin terkirim.')));
      Navigator.of(context).pop(true);
    } on LeaveException catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(leaveMessage(e.failure))));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final days = _end.difference(_start).inDays + 1;
    return Scaffold(
      appBar: AppBar(title: const Text('Ajukan Izin')),
      body: ResponsiveBody(
        bottom: false,
        child: ListView(
          padding: const EdgeInsets.all(16),
          children: [
            Text('Jenis', style: theme.textTheme.titleMedium),
            const SizedBox(height: 8),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                for (final k in LeaveKind.values)
                  ChoiceChip(
                    key: Key('kind-${k.wire}'),
                    label: Text(k.label),
                    selected: k == _kind,
                    onSelected: _busy ? null : (_) => setState(() => _kind = k),
                  ),
              ],
            ),
            const SizedBox(height: 16),
            Text('Tanggal', style: theme.textTheme.titleMedium),
            const SizedBox(height: 8),
            Card(
              margin: EdgeInsets.zero,
              child: ListTile(
                key: const Key('leave-range'),
                leading: const Icon(Icons.date_range_outlined),
                title: Text(formatRange(_start, _end)),
                subtitle: Text('$days hari · paling lama 30 hari'),
                onTap: _busy ? null : _pickRange,
              ),
            ),
            const SizedBox(height: 16),
            TextField(
              key: const Key('leave-reason'),
              controller: _reason,
              enabled: !_busy,
              minLines: 3,
              maxLines: 8,
              maxLength: 2000,
              textCapitalization: TextCapitalization.sentences,
              decoration: const InputDecoration(
                labelText: 'Alasan',
                hintText: 'Misalnya: demam, kontrol ke dokter',
                border: OutlineInputBorder(),
              ),
            ),
            const SizedBox(height: 8),
            Text(
              'Lampiran (opsional, maks. $kMaxLeaveAttachments)',
              style: theme.textTheme.titleMedium,
            ),
            for (final f in _files)
              AttachmentTile(
                attachment: f,
                onRemove: _busy ? null : () => setState(() => _files.remove(f)),
              ),
            const SizedBox(height: 8),
            AddAttachmentButton(
              purpose: AttachmentPurpose.leaveRequest,
              enabled: !_busy && _files.length < kMaxLeaveAttachments,
              onUploaded: (f) {
                if (_files.length < kMaxLeaveAttachments) {
                  setState(() => _files.add(f));
                }
              },
            ),
          ],
        ),
      ),
      bottomNavigationBar: BottomActions(
        children: [
          FilledButton.icon(
            key: const Key('submit-leave'),
            onPressed: _busy ? null : _submit,
            icon: _busy
                ? const SizedBox.square(
                    dimension: 18,
                    child: CircularProgressIndicator(strokeWidth: 2),
                  )
                : const Icon(Icons.send_outlined),
            label: const Text('Kirim'),
          ),
        ],
      ),
    );
  }
}
