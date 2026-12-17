import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../app/router.dart';
import '../data/attendance_api.dart';
import '../data/attendance_models.dart';

/// Bottom sheet to start attendance for a slot: manual or QR. Opens the
/// session page (an existing session for today's slot is reused).
class OpenSessionSheet extends StatefulWidget {
  const OpenSessionSheet({
    super.key,
    required this.classSubjectId,
    required this.scheduleId,
    required this.title,
  });

  final String classSubjectId;
  final String? scheduleId;
  final String title;

  static Future<void> show(
    BuildContext context, {
    required String classSubjectId,
    String? scheduleId,
    required String title,
  }) => showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    useSafeArea: true,
    builder: (_) => RepositoryProvider.value(
      value: context.read<AttendanceApi>(),
      child: OpenSessionSheet(
        classSubjectId: classSubjectId,
        scheduleId: scheduleId,
        title: title,
      ),
    ),
  );

  @override
  State<OpenSessionSheet> createState() => _OpenSessionSheetState();
}

class _OpenSessionSheetState extends State<OpenSessionSheet> {
  bool _busy = false;
  String? _error;

  Future<void> _open(AttendanceMethod method) async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final detail = await context.read<AttendanceApi>().openSession(
        classSubjectId: widget.classSubjectId,
        scheduleId: widget.scheduleId,
        method: method,
      );
      if (!mounted) return;
      final router = GoRouter.of(context);
      Navigator.of(context).pop();
      await router.push(Routes.attendanceSession(detail.session.id));
    } on AttendanceException catch (e) {
      if (!mounted) return;
      setState(() {
        _busy = false;
        _error = attendanceMessage(e.failure);
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    return SafeArea(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(16),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              'Mulai presensi',
              style: Theme.of(context).textTheme.titleLarge,
            ),
            Text(widget.title),
            const SizedBox(height: 16),
            FilledButton.icon(
              onPressed: _busy ? null : () => _open(AttendanceMethod.manual),
              icon: const Icon(Icons.checklist),
              label: const Text('Manual'),
            ),
            const SizedBox(height: 8),
            OutlinedButton.icon(
              onPressed: _busy ? null : () => _open(AttendanceMethod.qr),
              icon: const Icon(Icons.qr_code_2),
              label: const Text('Kode QR (siswa memindai)'),
            ),
            if (_error case final error?) ...[
              const SizedBox(height: 12),
              Text(
                error,
                style: TextStyle(color: Theme.of(context).colorScheme.error),
              ),
            ],
          ],
        ),
      ),
    );
  }
}
