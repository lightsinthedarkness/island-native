using System;
using System.CodeDom.Compiler;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using IslandNative.V2.Core;
using IslandNative.V2.Services;
using Wpf.Ui.Controls;

namespace IslandNative.V2.Views;

public class TdLoginWindow : FluentWindow, IComponentConnector
{
	private readonly TdLibService _td;

	internal System.Windows.Controls.TextBlock StatusText;

	internal System.Windows.Controls.TextBlock DiagText;

	internal Wpf.Ui.Controls.TextBox ApiIdBox;

	internal Wpf.Ui.Controls.TextBox ApiHashBox;

	internal Wpf.Ui.Controls.TextBox PhoneBox;

	internal Wpf.Ui.Controls.TextBox CodeBox;

	internal Wpf.Ui.Controls.PasswordBox PasswordBox;

	internal Border QrHost;

	internal System.Windows.Controls.Image QrImage;

	private bool _contentLoaded;

	public TdLoginWindow(TdLibService td)
	{
		InitializeComponent();
		_td = td;
		if (_td.ApiId > 0)
		{
			ApiIdBox.Text = _td.ApiId.ToString();
		}
		if (!string.IsNullOrEmpty(_td.ApiHash))
		{
			ApiHashBox.Text = _td.ApiHash;
		}
		if (!string.IsNullOrEmpty(_td.Phone))
		{
			PhoneBox.Text = _td.Phone;
		}
		StatusText.Text = _td.Status;
		DiagText.Text = _td.DiagnosticSummary;
		UpdateQrVisual(_td.QrLink);
		_td.StatusChanged += OnTdStatusChanged;
		_td.QrLinkChanged += OnQrLinkChanged;
		base.Closed += delegate
		{
			_td.StatusChanged -= OnTdStatusChanged;
			_td.QrLinkChanged -= OnQrLinkChanged;
		};
	}

	private void OnTdStatusChanged(string status)
	{
		((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
		{
			StatusText.Text = status;
			DiagText.Text = _td.DiagnosticSummary;
		}, Array.Empty<object>());
	}

	private void OnQrLinkChanged(string link)
	{
		((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
		{
			UpdateQrVisual(link);
			DiagText.Text = _td.DiagnosticSummary;
		}, Array.Empty<object>());
	}

	private void UpdateQrVisual(string link)
	{
		if (string.IsNullOrWhiteSpace(link))
		{
			QrHost.Visibility = Visibility.Collapsed;
			QrImage.Source = null;
			return;
		}
		byte[] array = QrCode.RenderPng(link);
		if (array == null)
		{
			return;
		}
		BitmapImage bitmapImage = new BitmapImage();
		using MemoryStream streamSource = new MemoryStream(array);
		bitmapImage.BeginInit();
		bitmapImage.CacheOption = BitmapCacheOption.OnLoad;
		bitmapImage.StreamSource = streamSource;
		bitmapImage.EndInit();
		((Freezable)bitmapImage).Freeze();
		QrImage.Source = bitmapImage;
		QrHost.Visibility = Visibility.Visible;
	}

	private void OnConnectClick(object sender, RoutedEventArgs e)
	{
		if (!int.TryParse(ApiIdBox.Text.Trim(), out var result) || result <= 0)
		{
			StatusText.Text = "API ID harus berupa angka > 0";
		}
		else if (ApiHashBox.Text.Trim().Length < 16)
		{
			StatusText.Text = "API Hash minimal 16 karakter";
		}
		else
		{
			_td.BeginLogin(result, ApiHashBox.Text.Trim(), PhoneBox.Text.Trim());
		}
	}

	private void OnSubmitCodeClick(object sender, RoutedEventArgs e)
	{
		_td.SubmitCode(CodeBox.Text);
	}

	private void OnSubmitPasswordClick(object sender, RoutedEventArgs e)
	{
		_td.SubmitPassword(PasswordBox.Password);
	}

	public void TriggerQrLoginForTest()
	{
		OnQrLoginClick(this, new RoutedEventArgs());
	}

	private void OnQrLoginClick(object sender, RoutedEventArgs e)
	{
		int.TryParse(ApiIdBox.Text.Trim(), out var result);
		_td.RequestQrLogin((result > 0) ? new int?(result) : ((int?)null), ApiHashBox.Text.Trim());
	}

	private void OnResetSessionClick(object sender, RoutedEventArgs e)
	{
		_td.ResetSessionAndReconnect();
	}

	[DebuggerNonUserCode]
	[GeneratedCode("PresentationBuildTasks", "9.0.23.0")]
	public void InitializeComponent()
	{
		if (!_contentLoaded)
		{
			_contentLoaded = true;
			Uri resourceLocator = new Uri("/IslandNative;component/views/tdloginwindow.xaml", UriKind.Relative);
			Application.LoadComponent(this, resourceLocator);
		}
	}

	[DebuggerNonUserCode]
	[GeneratedCode("PresentationBuildTasks", "9.0.23.0")]
	[EditorBrowsable(EditorBrowsableState.Never)]
	void IComponentConnector.Connect(int connectionId, object target)
	{
		switch (connectionId)
		{
		case 1:
			StatusText = (System.Windows.Controls.TextBlock)target;
			break;
		case 2:
			DiagText = (System.Windows.Controls.TextBlock)target;
			break;
		case 3:
			ApiIdBox = (Wpf.Ui.Controls.TextBox)target;
			break;
		case 4:
			ApiHashBox = (Wpf.Ui.Controls.TextBox)target;
			break;
		case 5:
			PhoneBox = (Wpf.Ui.Controls.TextBox)target;
			break;
		case 6:
			((Wpf.Ui.Controls.Button)target).Click += OnConnectClick;
			break;
		case 7:
			CodeBox = (Wpf.Ui.Controls.TextBox)target;
			break;
		case 8:
			((Wpf.Ui.Controls.Button)target).Click += OnSubmitCodeClick;
			break;
		case 9:
			PasswordBox = (Wpf.Ui.Controls.PasswordBox)target;
			break;
		case 10:
			((Wpf.Ui.Controls.Button)target).Click += OnSubmitPasswordClick;
			break;
		case 11:
			((Wpf.Ui.Controls.Button)target).Click += OnQrLoginClick;
			break;
		case 12:
			((Wpf.Ui.Controls.Button)target).Click += OnResetSessionClick;
			break;
		case 13:
			QrHost = (Border)target;
			break;
		case 14:
			QrImage = (System.Windows.Controls.Image)target;
			break;
		default:
			_contentLoaded = true;
			break;
		}
	}
}
