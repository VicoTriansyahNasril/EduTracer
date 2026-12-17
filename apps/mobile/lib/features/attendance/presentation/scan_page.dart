import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:mobile_scanner/mobile_scanner.dart';

import '../../../core/ui/responsive.dart';

import '../data/attendance_api.dart';
import '../data/attendance_models.dart';

/// Builds the camera view; calls `onCode` with each scanned QR value.
typedef ScannerBuilder = Widget Function(
  BuildContext context,
  void Function(String) onCode,
);

Widget _cameraScanner(BuildContext context, void Function(String) onCode) =>
    MobileScanner(
      onDetect: (capture) {
        for (final code in capture.barcodes) {
          if (code.rawValue case final value?) onCode(value);
        }
      },
    );

/// Student scans the teacher's QR code to record their attendance.
class ScanPage extends StatefulWidget {
  const ScanPage({super.key, this.scanner = _cameraScanner});

  /// Injectable for tests (no camera).
  final ScannerBuilder scanner;

  @override
  State<ScanPage> createState() => _ScanPageState();
}

class _ScanPageState extends State<ScanPage> {
  bool _busy = false;
  ScanResult? _result;
  String? _error;

  Future<void> _onCode(String code) async {
    if (_busy || _result != null) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final result = await context.read<AttendanceApi>().scan(code);
      if (!mounted) return;
      setState(() {
        _busy = false;
        _result = result;
      });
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
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(title: const Text('Pindai QR presensi')),
      body: switch (_result) {
        final result? => ResponsiveBody(
          child: Center(
            child: SingleChildScrollView(
              padding: const EdgeInsets.all(24),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Icon(
                    Icons.check_circle_outline,
                    size: 72,
                    color: theme.colorScheme.primary,
                  ),
                  const SizedBox(height: 12),
                  Text(
                    result.created
                        ? 'Presensi tercatat: ${result.record.status.label}'
                        : 'Sudah tercatat: ${result.record.status.label}',
                    style: theme.textTheme.titleLarge,
                    textAlign: TextAlign.center,
                  ),
                  const SizedBox(height: 4),
                  Text(
                    '${result.session.subjectName} · ${result.session.className}',
                  ),
                  Text(formatDate(result.session.date)),
                  const SizedBox(height: 24),
                  FilledButton(
                    onPressed: () => Navigator.of(context).maybePop(),
                    child: const Text('Selesai'),
                  ),
                ],
              ),
            ),
          ),
        ),
        null => SafeArea(
          child: Column(
            children: [
              Expanded(child: widget.scanner(context, _onCode)),
              Padding(
                padding: const EdgeInsets.all(16),
                child: _busy
                    ? const LinearProgressIndicator()
                    : Text(
                        _error ?? 'Arahkan kamera ke kode QR di layar guru.',
                        textAlign: TextAlign.center,
                        style: _error == null
                            ? null
                            : TextStyle(color: theme.colorScheme.error),
                      ),
              ),
            ],
          ),
        ),
      },
    );
  }
}
